//! GPUI owns the view hierarchy. Each Terminal owns exactly one Ghostty surface.
use crate::launch::ProcessSpec;
use gpui::{App, NativeView, Window, rgb};
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::fs;
use std::path::Path;
use std::ptr::NonNull;
use std::rc::Rc;
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Title(String),
    Progress(bool, Option<u8>),
    Attention(Option<String>),
    Input,
    Submit,
    ApprovalShortcut,
    Exited,
}

// Matches ghostty_env_var_s. The C side copies strings during surface creation.
#[repr(C)]
struct EnvVar {
    key: *const c_char,
    value: *const c_char,
}

type Sink = unsafe extern "C" fn(*const c_void, i32, i32, *const c_char);

unsafe extern "C" {
    fn simul_term_init(background: *mut u32) -> bool;
    fn simul_term_shutdown();
    fn simul_term_background() -> u32;
    fn simul_term_new(
        command: *const c_char,
        directory: *const c_char,
        env: *const EnvVar,
        count: usize,
        images: *const c_char,
        events: *const c_void,
        send: Sink,
    ) -> *mut c_void;
    fn simul_term_close(view: *mut c_void);
    fn simul_term_show(view: *mut c_void, visible: bool);
    fn simul_term_screen(view: *mut c_void) -> *mut c_char;
    fn simul_term_paste(view: *mut c_void, text: *const c_char, len: usize);
    fn simul_term_return(view: *mut c_void);
    fn simul_term_pid(view: *mut c_void) -> u32;
    fn simul_term_exited(view: *mut c_void) -> bool;
    fn simul_term_has_frame(view: *mut c_void) -> bool;
    fn simul_term_copy(view: *mut c_void);
    fn simul_term_paste_clipboard(view: *mut c_void);
    fn simul_term_select_all(view: *mut c_void);
}

type Events = RefCell<Vec<Event>>;

// Only called on the main thread. The view clears its sink before releasing
// the surface, and Ghostty owns the message bytes until this call returns.
unsafe extern "C" fn deliver(ctx: *const c_void, kind: i32, value: i32, message: *const c_char) {
    let events = unsafe { &*ctx.cast::<Events>() };
    let text = || {
        (!message.is_null()).then(|| {
            unsafe { CStr::from_ptr(message) }
                .to_string_lossy()
                .into_owned()
        })
    };
    // TermEvent in native/terminal.m. Only percentages 0 through 100 are determinate.
    let event = match kind {
        0 => Event::Title(text().unwrap_or_default()),
        1 => Event::Progress(true, u8::try_from(value).ok().filter(|n| *n <= 100)),
        2 => Event::Attention(text().filter(|s| !s.is_empty())),
        3 if value == 1 => Event::Submit,
        3 if value == 2 => Event::ApprovalShortcut,
        3 => Event::Input,
        4 => Event::Exited,
        5 => Event::Progress(false, None),
        _ => return,
    };
    let mut pending = events.borrow_mut();
    let wake = pending.is_empty();
    if pending.last() != Some(&event) {
        pending.push(event);
    }
    drop(pending);
    if wake {
        crate::mac::simul_wake();
    }
}

pub fn init() -> Result<u32, String> {
    let mut background = 0;
    if !unsafe { simul_term_init(&mut background) } {
        return Err("Couldn't start Ghostty.".into());
    }
    clear_old_pastes(&crate::store::pastes_dir());
    Ok(background)
}

// Clean up only our generated images. A development override can point to
// a folder containing unrelated files.
fn clear_old_pastes(root: &Path) {
    if !fs::symlink_metadata(root).is_ok_and(|m| m.is_dir()) {
        return;
    }
    let Ok(folders) = fs::read_dir(root) else {
        return;
    };
    for dir in folders.flatten() {
        if !dir.file_type().is_ok_and(|t| t.is_dir())
            || Uuid::parse_str(&dir.file_name().to_string_lossy()).is_err()
        {
            continue;
        }
        let Ok(entries) = fs::read_dir(dir.path()) else {
            continue;
        };
        for file in entries.flatten() {
            let name = file.file_name();
            let name = name.to_string_lossy();
            let Some(id) = name
                .strip_prefix("paste-")
                .and_then(|s| s.strip_suffix(".png"))
            else {
                continue;
            };
            // Swift used milliseconds. New images use UUIDs.
            if (id.parse::<u64>().is_ok() || Uuid::parse_str(id).is_ok())
                && file.file_type().is_ok_and(|t| t.is_file())
            {
                let _ = fs::remove_file(file.path());
            }
        }
        let _ = fs::remove_dir(dir.path());
    }
}

pub fn shutdown() {
    unsafe { simul_term_shutdown() }
}

struct View(NonNull<c_void>);

impl Drop for View {
    fn drop(&mut self) {
        unsafe { simul_term_close(self.0.as_ptr()) };
    }
}

pub struct Terminal {
    pub native: NativeView,
    // boffin: invalidate the native callback before dropping its event queue.
    view: View,
    pending: Rc<Events>,
}

fn string(value: &str) -> Result<CString, String> {
    CString::new(value).map_err(|_| "A terminal setting contains a null character.".into())
}

fn env_entry(key: &str, value: &str) -> Result<(CString, CString), String> {
    if key.is_empty() || key.contains('=') {
        return Err("Invalid terminal environment variable name.".into());
    }
    Ok((string(key)?, string(value)?))
}

impl Terminal {
    pub fn new(spec: &ProcessSpec, window: &mut Window, cx: &mut App) -> Result<Self, String> {
        if spec.command.trim().is_empty() {
            return Err("Missing terminal command.".into());
        }
        // Ghostty falls back to another directory if this one is missing.
        let cwd = Path::new(&spec.working_directory);
        if !cwd.is_absolute() || !cwd.is_dir() {
            return Err(format!("Can't open folder {}.", cwd.display()));
        }
        let command = string(&spec.command)?;
        let directory = string(&spec.working_directory)?;
        let entries = spec
            .environment
            .iter()
            .map(|(key, value)| env_entry(key, value))
            .collect::<Result<Vec<_>, _>>()?;
        let vars = entries
            .iter()
            .map(|(key, value)| EnvVar {
                key: key.as_ptr(),
                value: value.as_ptr(),
            })
            .collect::<Vec<_>>();
        let folder = crate::store::pastes_dir().join(Uuid::new_v4().to_string());
        let images = string(&folder.to_string_lossy())?;
        let pending = Rc::new(Events::default());
        let ptr = unsafe {
            simul_term_new(
                command.as_ptr(),
                directory.as_ptr(),
                vars.as_ptr(),
                vars.len(),
                images.as_ptr(),
                Rc::as_ptr(&pending).cast(),
                deliver,
            )
        };
        let view = View(NonNull::new(ptr).ok_or("Couldn't start the terminal.")?);
        // SAFETY: simul_term_new returned a retained, unattached NSView.
        let native = unsafe { NativeView::new(view.0, window, cx) }
            .map_err(|err| format!("Couldn't display the terminal. {err}"))?;
        native.set_background(rgb(unsafe { simul_term_background() }), cx);
        Ok(Self {
            native,
            view,
            pending,
        })
    }

    fn ptr(&self) -> *mut c_void {
        self.view.0.as_ptr()
    }

    pub fn events(&self) -> Vec<Event> {
        self.pending.take()
    }

    pub fn show(&self, visible: bool) {
        unsafe { simul_term_show(self.ptr(), visible) }
    }

    pub fn screen(&self) -> String {
        let text = unsafe { simul_term_screen(self.ptr()) };
        if text.is_null() {
            return String::new();
        }
        // The native side returns a strdup copy, independent of the surface.
        unsafe {
            let owned = CStr::from_ptr(text).to_string_lossy().into_owned();
            libc::free(text.cast());
            owned
        }
    }

    pub fn paste(&self, text: &str) {
        if let Ok(s) = string(text) {
            unsafe { simul_term_paste(self.ptr(), s.as_ptr(), text.len()) }
        }
    }

    pub fn press_return(&self) {
        unsafe { simul_term_return(self.ptr()) }
    }
    pub fn pid(&self) -> u32 {
        unsafe { simul_term_pid(self.ptr()) }
    }
    pub fn exited(&self) -> bool {
        unsafe { simul_term_exited(self.ptr()) }
    }
    pub fn has_frame(&self) -> bool {
        unsafe { simul_term_has_frame(self.ptr()) }
    }
    pub fn copy(&self) {
        unsafe { simul_term_copy(self.ptr()) }
    }
    pub fn paste_clipboard(&self) {
        unsafe { simul_term_paste_clipboard(self.ptr()) }
    }
    pub fn select_all(&self) {
        unsafe { simul_term_select_all(self.ptr()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn rejects_truncated_launch_values() {
        assert!(string("name\0suffix").is_err());
        assert!(env_entry("PATH=x", "y").is_err());
        assert!(env_entry("FOO", "a\0b").is_err());
        assert_eq!(env_entry("FOO", "a=b").unwrap().1.to_bytes(), b"a=b");
    }

    #[test]
    fn terminal_events_keep_progress_transitions_and_copy_temporary_messages() {
        let pending = Events::default();
        let ctx = (&raw const pending).cast();
        let title = CString::new("Build").unwrap();
        unsafe {
            deliver(ctx, 0, 0, title.as_ptr());
            deliver(ctx, 1, -1, std::ptr::null());
            deliver(ctx, 1, 43, std::ptr::null());
            deliver(ctx, 1, 43, std::ptr::null());
            deliver(ctx, 5, 0, std::ptr::null());
            deliver(ctx, 2, 0, c"Ready".as_ptr());
            deliver(ctx, 4, 0, std::ptr::null());
        }
        drop(title);
        assert_eq!(
            pending.take(),
            [
                Event::Title("Build".into()),
                Event::Progress(true, None),
                Event::Progress(true, Some(43)),
                Event::Progress(false, None),
                Event::Attention(Some("Ready".into())),
                Event::Exited,
            ]
        );
    }

    #[test]
    fn paste_cleanup_keeps_neighbor_files_and_ignores_links() {
        let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let dir = root.join(Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("paste-123.png"), []).unwrap();
        let image = dir.join(format!("paste-{}.png", Uuid::new_v4()));
        fs::write(&image, []).unwrap();
        fs::write(dir.join("paste-other.png"), []).unwrap();
        fs::write(root.join("paste-123.png"), []).unwrap();
        symlink(&root, root.join(Uuid::new_v4().to_string())).unwrap();
        clear_old_pastes(&root);
        assert!(root.join("paste-123.png").is_file());
        assert!(!dir.join("paste-123.png").exists());
        assert!(!image.exists());
        assert!(dir.join("paste-other.png").is_file());
        fs::remove_dir_all(&root).unwrap();
    }
}
