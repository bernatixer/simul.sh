use gpui::{App, NativeView, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::NonNull;
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

unsafe extern "C" {
    fn mac_prepare(isolated: bool) -> bool;
    fn mac_other_instance() -> bool;
    fn mac_dark();
    fn mac_setup(view: *mut c_void, dev: bool, notifications: bool) -> bool;
    fn mac_pref(key: *const c_char) -> *mut c_char;
    fn mac_set_text(key: *const c_char, value: *const c_char);
    fn mac_set_bool(key: *const c_char, value: bool);
    fn mac_field(
        text: *const c_char,
        placeholder: *const c_char,
        id: *const c_char,
        title: bool,
        background: u32,
    ) -> *mut c_void;
    fn mac_field_free(field: *mut c_void);
    fn mac_field_text(field: *mut c_void) -> *mut c_char;
    fn mac_field_placeholder(field: *mut c_void, text: *const c_char);
    fn mac_menu(json: *const c_char);
    fn mac_modes(draft: bool, rename: bool, popup: bool, live: usize, dirty: bool);
    fn mac_choose(path: *const c_char);
    fn mac_confirm(action: *const c_char, id: *const c_char);
    fn mac_error(message: *const c_char);
    fn mac_file(path: *const c_char, copy: bool);
    fn mac_notify(id: *const c_char, title: *const c_char, message: *const c_char);
    fn mac_accent() -> u32;
    fn mac_sidebar(bg: u32) -> u32;
    fn mac_active() -> bool;
    fn mac_inset() -> f32;
    fn mac_quit();
    fn showSettings();
    fn showUpdates();
    fn mac_test_frame();
    fn mac_test_key(code: u16, flags: u32, text: *const c_char);
}

pub enum Message {
    Wake,
    Command(String, String),
}

static SENDER: OnceLock<async_channel::Sender<Message>> = OnceLock::new();
static PENDING: AtomicBool = AtomicBool::new(false);

// Ghostty and AppKit can call back during a view update. A queued wake lets
// GPUI finish that update before we touch its entities again.
#[unsafe(no_mangle)]
pub extern "C" fn simul_wake() {
    if let Some(tx) = SENDER.get()
        && !PENDING.swap(true, Ordering::AcqRel)
    {
        let _ = tx.try_send(Message::Wake);
    }
}

pub fn begin_drain() {
    PENDING.store(false, Ordering::Release);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn simul_command(key: *const c_char, value: *const c_char) {
    if let Some(tx) = SENDER.get()
        && !key.is_null()
    {
        // SAFETY: mac.h borrows the UTF-8 bytes only for this call.
        let key = unsafe { CStr::from_ptr(key) }
            .to_string_lossy()
            .into_owned();
        let value = if value.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(value) }
                .to_string_lossy()
                .into_owned()
        };
        let _ = tx.try_send(Message::Command(key, value));
    }
}

pub fn prepare(isolated: bool) -> Result<async_channel::Receiver<Message>, String> {
    let (tx, rx) = async_channel::unbounded();
    SENDER.set(tx).map_err(|_| "App already started")?;
    if !unsafe { mac_prepare(isolated) } {
        return Err("The macOS quit confirmation could not be registered.".into());
    }
    Ok(rx)
}

pub fn setup(window: &Window, dev: bool, notifications: bool) -> Result<(), String> {
    let RawWindowHandle::AppKit(raw) = HasWindowHandle::window_handle(window)
        .map_err(|e| e.to_string())?
        .as_raw()
    else {
        return Err("An AppKit window is required.".into());
    };
    if unsafe { mac_setup(raw.ns_view.as_ptr(), dev, notifications) } {
        Ok(())
    } else {
        Err("Could not attach the macOS session window.".into())
    }
}

pub fn other_instance() -> bool {
    unsafe { mac_other_instance() }
}
pub fn dark() {
    unsafe { mac_dark() }
}
pub fn active() -> bool {
    unsafe { mac_active() }
}
pub fn inset() -> f32 {
    unsafe { mac_inset() }
}
pub fn accent() -> u32 {
    unsafe { mac_accent() }
}
pub fn sidebar(background: u32) -> u32 {
    unsafe { mac_sidebar(background) }
}
pub fn quit() {
    unsafe { mac_quit() }
}
pub fn settings() {
    unsafe { showSettings() }
}
pub fn updates() {
    unsafe { showUpdates() }
}
pub fn choose(path: &str) {
    unsafe { mac_choose(string(path).as_ptr()) }
}
pub fn error(message: &str) {
    unsafe { mac_error(string(message).as_ptr()) }
}
pub fn file(path: &str, copy: bool) {
    unsafe { mac_file(string(path).as_ptr(), copy) }
}
pub fn confirm(delete: bool, id: &str) {
    let command = if delete { c"delete" } else { c"archive" };
    unsafe { mac_confirm(command.as_ptr(), string(id).as_ptr()) }
}
pub fn notify(id: &str, title: &str, message: Option<&str>) {
    let message = message.map(string);
    unsafe {
        mac_notify(
            string(id).as_ptr(),
            string(title).as_ptr(),
            message.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
        );
    }
}
pub fn menu(json: &str) {
    unsafe { mac_menu(string(json).as_ptr()) }
}
pub fn modes(draft: bool, rename: bool, popup: bool, live: usize, dirty: bool) {
    unsafe { mac_modes(draft, rename, popup, live, dirty) }
}
pub fn test_frame() {
    unsafe { mac_test_frame() }
}
pub fn test_key(code: u16, flags: u32, text: &str) {
    unsafe { mac_test_key(code, flags, string(text).as_ptr()) }
}

fn string(s: &str) -> CString {
    CString::new(s).unwrap_or_else(|_| CString::new(s.replace('\0', "�")).unwrap())
}

// SAFETY: mac_pref and mac_field_text return strdup copies or null.
unsafe fn take_string(s: *mut c_char) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let text = unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned();
    unsafe { libc::free(s.cast()) };
    Some(text)
}

pub struct Field {
    pub native: NativeView,
    ptr: NonNull<c_void>,
}

impl Field {
    pub fn new(
        value: &str,
        placeholder: &str,
        id: &str,
        title: bool,
        background: u32,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        // SAFETY: mac_field creates a retained, unattached NSTextField on the main thread.
        let ptr = NonNull::new(unsafe {
            mac_field(
                string(value).as_ptr(),
                string(placeholder).as_ptr(),
                string(id).as_ptr(),
                title,
                background,
            )
        })
        .expect("AppKit text field");
        let native = unsafe { NativeView::new(ptr, window, cx) }.expect("AppKit native view");
        native.set_background(gpui::rgb(background), cx);
        Self { native, ptr }
    }
    pub fn text(&self) -> String {
        unsafe { take_string(mac_field_text(self.ptr.as_ptr())) }.unwrap_or_default()
    }
    pub fn placeholder(&self, text: &str) {
        unsafe { mac_field_placeholder(self.ptr.as_ptr(), string(text).as_ptr()) }
    }
}

impl Drop for Field {
    fn drop(&mut self) {
        unsafe { mac_field_free(self.ptr.as_ptr()) }
    }
}

pub struct Preferences {
    pub agent: String,
    pub directory_mode: String,
    pub custom_directory: String,
    pub skip_permissions: bool,
    pub sidebar_visible: bool,
    pub show_details: bool,
    pub show_limits: bool,
    pub sleeping_collapsed: bool,
    pub limits_collapsed: bool,
    pub menu_bar: bool,
    pub notifications: bool,
    pub confirm_close: bool,
}

fn pref(key: &str) -> Option<String> {
    unsafe { take_string(mac_pref(string(key).as_ptr())) }
}

pub fn set_bool(key: &str, on: bool) {
    unsafe { mac_set_bool(string(key).as_ptr(), on) }
}
pub fn default_agent(agent: &str) {
    unsafe { mac_set_text(c"newSession.lastAgent".as_ptr(), string(agent).as_ptr()) }
}
pub fn extra(agent: &str) -> String {
    pref(&format!("agent.{agent}.extraArguments")).unwrap_or_default()
}

impl Preferences {
    pub fn load() -> Self {
        let flag = |name, default| pref(name).map_or(default, |s| s == "1");
        let agent = pref("newSession.lastAgent")
            .filter(|agent| crate::model::AGENTS.iter().any(|(id, _)| agent == id))
            .unwrap_or_else(|| "claude".into());
        Self {
            agent,
            directory_mode: pref("newSession.directoryMode").unwrap_or_default(),
            custom_directory: pref("newSession.customDirectory").unwrap_or_default(),
            skip_permissions: flag("newSession.skipPermissions", false),
            sidebar_visible: flag("sidebar.visible", true),
            show_details: flag("sidebar.showDetails", true),
            show_limits: flag("sidebar.showLimits", true),
            sleeping_collapsed: flag("sidebar.sleepingCollapsed", false),
            limits_collapsed: flag("sidebar.limitsCollapsed", false),
            menu_bar: flag("menuBar.show", true),
            notifications: flag("notifications.enabled", true),
            confirm_close: flag("sessions.confirmClose", true),
        }
    }
}
