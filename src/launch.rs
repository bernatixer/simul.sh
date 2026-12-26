//! Resolve executables in the login shell's PATH and pass a single quoted
//! command to libghostty. Calls that inspect the shell or disk run off the UI thread.
use crate::{
    model::{AGENTS, Session},
    store,
};
use std::collections::HashMap;
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

mod conversations;
pub mod feed;
pub(crate) mod probe;
#[cfg(test)]
mod tests;

pub use conversations::{claude_last_reply, codex_thread_id};

pub struct ProcessSpec {
    pub command: String,
    pub working_directory: String,
    pub environment: HashMap<String, String>,
}

pub fn test_mode() -> bool {
    static TEST: OnceLock<bool> = OnceLock::new();
    *TEST.get_or_init(|| {
        store::override_dir().is_some_and(Path::is_absolute)
            && std::env::var_os("SIMUL_TEST_MODE").is_some_and(|s| s == "1")
    })
}

fn keep_variable(key: &str) -> bool {
    matches!(
        key,
        "HOME"
            | "USER"
            | "LOGNAME"
            | "SHELL"
            | "TMPDIR"
            | "PATH"
            | "LANG"
            | "SSH_AUTH_SOCK"
            | "COMMAND_MODE"
            | "XPC_FLAGS"
            | "XPC_SERVICE_NAME"
            | "__CF_USER_TEXT_ENCODING"
            | "__CFBundleIdentifier"
            | "SECURITYSESSIONID"
            | "LaunchInstanceID"
    ) || key.starts_with("LC_")
}

/// Match a Dock launch even when an agent started Simul from a terminal.
///
/// # Safety
/// Call once at startup, before any other thread can read the environment.
pub unsafe fn scrub_environment() {
    test_mode(); // retain the data directory and test setting before removing them
    for (key, _) in std::env::vars_os() {
        if !key.to_str().is_some_and(keep_variable) {
            // SAFETY: the caller guarantees single-threaded startup.
            unsafe { std::env::remove_var(key) };
        }
    }
}

struct Login {
    shell: String,
    environment: HashMap<String, String>,
}

// A script with #!/usr/bin/env must not find its interpreter in the project.
fn absolute_path_entries(path: &str) -> String {
    let entries = path
        .split(':')
        .filter(|dir| dir.starts_with('/'))
        .collect::<Vec<_>>();
    if entries.is_empty() {
        "/usr/bin:/bin:/usr/sbin:/sbin".into()
    } else {
        entries.join(":")
    }
}

fn shell_environment(bytes: &[u8]) -> HashMap<String, String> {
    bytes
        .split(|&b| b == 0)
        .filter_map(|line| {
            let (key, value) = std::str::from_utf8(line).ok()?.split_once('=')?;
            if key == "PATH" {
                return Some((key.into(), absolute_path_entries(value)));
            }
            matches!(
                key,
                "EDITOR"
                    | "VISUAL"
                    | "LANG"
                    | "LC_ALL"
                    | "LC_CTYPE"
                    | "PAGER"
                    | "MANPAGER"
                    | "HOMEBREW_PREFIX"
            )
            .then(|| (key.into(), value.into()))
        })
        .collect()
}

fn login() -> &'static Login {
    static LOGIN: OnceLock<Login> = OnceLock::new();
    LOGIN.get_or_init(|| {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
        let path = absolute_path_entries(&std::env::var("PATH").unwrap_or_default());
        let mut environment = HashMap::new();
        if !test_mode() && is_executable(Path::new(&shell)) {
            for interactive in [true, false] {
                let mut cmd = Command::new(&shell);
                cmd.arg("-l");
                if interactive {
                    cmd.arg("-i");
                }
                cmd.args(["-c", r#"/usr/bin/printf '\0'; /usr/bin/env -0"#])
                    .env("PATH", &path)
                    .env("TMUX", "1");
                if let Some(home) = std::env::home_dir() {
                    cmd.current_dir(home);
                }
                if let Ok(bytes) = probe::output(&mut cmd, Duration::from_secs(8)) {
                    environment = shell_environment(&bytes);
                    if environment.contains_key("PATH") {
                        break;
                    }
                }
            }
        }
        environment.entry("PATH".into()).or_insert(path);
        Login { shell, environment }
    })
}

fn can_execute(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: path is a NUL-terminated string valid for this call.
    unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
}

fn is_executable(path: &Path) -> bool {
    path.is_absolute() && path.is_file() && can_execute(path)
}

fn executable(agent: &str, login: &Login) -> Result<PathBuf, String> {
    if agent == "shell" {
        let path = PathBuf::from(&login.shell);
        if is_executable(&path) {
            return Ok(path);
        }
        return Err(format!("Cannot run the login shell at {}.", login.shell));
    }
    if !matches!(agent, "claude" | "codex" | "opencode") {
        return Err(format!("Unknown agent “{agent}”."));
    }
    let mut paths: Vec<_> = std::env::split_paths(&login.environment["PATH"]).collect();
    if !test_mode() {
        paths.extend([
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ]);
        if let Some(home) = std::env::home_dir() {
            paths.extend([home.join(".local/bin"), home.join(".cargo/bin")]);
        }
    }
    paths
        .into_iter()
        .map(|directory| directory.join(agent))
        .find(|path| is_executable(path))
        .ok_or_else(|| {
            format!(
                "Cannot find “{agent}”. Check that it is installed and visible in {}.",
                login.shell
            )
        })
}

pub(crate) fn usage_command(agent: &str) -> Option<Command> {
    if test_mode() || !matches!(agent, "codex" | "claude") {
        return None;
    }
    let login = login();
    let mut command = Command::new(executable(agent, login).ok()?);
    command
        .envs(&login.environment)
        .current_dir(std::env::home_dir()?);
    Some(command)
}

fn split_arguments(text: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut started = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' && quote != Some('\'') {
            word.push(
                chars
                    .next()
                    .ok_or("Missing character after the backslash in extra arguments.")?,
            );
            started = true;
        } else if let Some(end) = quote {
            if c == end {
                quote = None;
            } else {
                word.push(c);
            }
        } else if matches!(c, '\'' | '"') {
            quote = Some(c);
            started = true;
        } else if c.is_whitespace() {
            if started {
                words.push(std::mem::take(&mut word));
            }
            started = false;
        } else {
            word.push(c);
            started = true;
        }
    }
    if quote.is_some() {
        return Err("Missing closing quote in extra arguments.".into());
    }
    if started {
        words.push(word);
    }
    Ok(words)
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn arguments(
    session: &Session,
    extra: &str,
    claude_projects: Option<&Path>,
) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    if session.agent_id == "codex" {
        for setting in [
            r#"tui.terminal_title=["run-state","thread-id"]"#,
            "tui.notifications=true",
            r#"tui.notification_method="osc9""#,
            r#"tui.notification_condition="always""#,
        ] {
            args.extend(["-c".to_owned(), setting.into()]);
        }
    }
    args.extend(split_arguments(extra)?);
    if session.skip_permissions {
        match session.agent_id.as_str() {
            "claude" | "opencode" => args.push("--dangerously-skip-permissions".into()),
            "codex" => args.push("--dangerously-bypass-approvals-and-sandbox".into()),
            _ => {}
        }
    }
    if let Some(id) = &session.agent_session_id
        && !conversations::valid_id(id)
    {
        return Err("The conversation ID is invalid.".into());
    }
    match session.agent_id.as_str() {
        "claude" => {
            let id = session
                .agent_session_id
                .clone()
                .unwrap_or_else(|| session.id.to_ascii_lowercase());
            let found = match claude_projects {
                Some(projects) => conversations::claude_transcript(projects, &id)
                    .map_err(|e| format!("Cannot check the Claude transcript. {e}"))?
                    .is_some(),
                None => false,
            };
            args.push(if found { "--resume" } else { "--session-id" }.into());
            args.push(id);
        }
        "codex" => {
            if let Some(id) = &session.agent_session_id {
                args.extend(["resume".into(), id.clone()]);
            }
        }
        _ => {}
    }
    Ok(args)
}

fn validate(session: &Session, extra_arguments: &str) -> Result<(), String> {
    if !session.is_active() {
        return Err("Session is archived or asleep.".into());
    }
    if !AGENTS.iter().any(|(id, _)| *id == session.agent_id) {
        return Err(format!("Unknown agent “{}”.", session.agent_id));
    }
    let directory = Path::new(&session.working_directory);
    if !directory.is_absolute() || !directory.is_dir() || !can_execute(directory) {
        return Err(format!("Cannot open the folder “{}”.", directory.display()));
    }
    if extra_arguments.contains('\0') {
        return Err("Invalid character in extra arguments.".into());
    }
    Ok(())
}

pub fn prepare(session: &Session, extra_arguments: &str) -> Result<ProcessSpec, String> {
    validate(session, extra_arguments)?;
    let projects = (!test_mode() && session.agent_id == "claude")
        .then(conversations::projects)
        .flatten();
    let args = arguments(session, extra_arguments, projects.as_deref())?;
    let login = login();
    let path = executable(&session.agent_id, login)?;
    let executable = path
        .to_str()
        .ok_or("The executable path is not valid UTF-8.")?;
    let command = std::iter::once(quote(executable))
        .chain(args.iter().map(|a| quote(a)))
        .collect::<Vec<_>>()
        .join(" ");
    Ok(ProcessSpec {
        command,
        working_directory: session.working_directory.clone(),
        environment: login.environment.clone(),
    })
}
