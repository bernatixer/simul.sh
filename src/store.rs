use crate::model::Session;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use uuid::Uuid;

#[cfg(test)]
mod tests;

pub(crate) fn override_dir() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| std::env::var_os("SIMUL_DATA_DIR").map(PathBuf::from))
        .as_deref()
}

pub fn data_dir() -> PathBuf {
    override_dir().map(Path::to_owned).unwrap_or_else(|| {
        std::env::home_dir()
            .expect("No home directory")
            .join("Library/Application Support/Simul")
    })
}

pub fn pastes_dir() -> PathBuf {
    match override_dir() {
        Some(dir) => dir.join("pastes"),
        None => std::env::home_dir()
            .expect("No home directory")
            .join("Library/Caches/Simul/pastes"),
    }
}

fn migrate(dir: &Path) -> io::Result<()> {
    let old = dir.with_file_name("AgentSessions");
    if dir.try_exists()? || !old.try_exists()? {
        return Ok(());
    }
    let from = CString::new(old.as_os_str().as_bytes())?;
    let to = CString::new(dir.as_os_str().as_bytes())?;
    // SAFETY: Both paths are NUL-terminated for the duration of the call.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[derive(Deserialize)]
struct Header {
    version: u64,
}

#[derive(Deserialize)]
struct Contents {
    sessions: Vec<Session>,
}

#[derive(Serialize)]
struct Snapshot<'a> {
    version: u64,
    sessions: &'a [Session],
}

const VERSION: u64 = 1;

fn validate_ids(sessions: &[Session]) -> Result<(), String> {
    let mut ids = HashSet::new();
    for session in sessions {
        let id = Uuid::parse_str(&session.id).map_err(|_| "Invalid session ID")?;
        if session.id.len() != 36 {
            return Err("Invalid session ID".into());
        }
        if !ids.insert(id) {
            return Err("Duplicate session ID".into());
        }
        if let Some(folder) = &session.folder_id
            && (folder.len() != 36 || Uuid::parse_str(folder).is_err())
        {
            return Err("Invalid folder ID".into());
        }
    }
    Ok(())
}

enum LoadError {
    Unsupported(u64),
    Invalid(String),
}

impl LoadError {
    fn message(self) -> String {
        match self {
            Self::Unsupported(version) => {
                format!("Unsupported session format {version}. Use a compatible version of Simul.")
            }
            Self::Invalid(message) => message,
        }
    }
}

fn decode(data: &[u8]) -> Result<Vec<Session>, LoadError> {
    // Read the version first. Future records may have a different schema.
    let Header { version } =
        serde_json::from_slice(data).map_err(|e| LoadError::Invalid(e.to_string()))?;
    if version != VERSION {
        return Err(LoadError::Unsupported(version));
    }
    let Contents { mut sessions } =
        serde_json::from_slice(data).map_err(|e| LoadError::Invalid(e.to_string()))?;
    validate_ids(&sessions).map_err(LoadError::Invalid)?;
    for s in &mut sessions {
        s.id.make_ascii_uppercase();
        if let Some(id) = &mut s.folder_id {
            id.make_ascii_uppercase();
        }
    }
    Ok(sessions)
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let mut file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Cannot open {}. {e}", path.display())),
    };
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err(format!("{} is not a regular file.", path.display()));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|e| format!("Cannot read {}. {e}", path.display()))?;
    Ok(Some(bytes))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = path.with_file_name(format!(".sessions-{}.tmp", Uuid::new_v4()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_data()?;
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

struct Revision {
    bytes: Option<Vec<u8>>,
    recovered: bool,
}

struct StoreLock(File);

impl Drop for StoreLock {
    fn drop(&mut self) {
        // A concurrent fork can hold a copy of the descriptor until exec.
        let _ = self.0.unlock();
    }
}

pub struct Store {
    dir: PathBuf,
    _lock: StoreLock,
    current: Mutex<Revision>,
}

impl Store {
    pub fn open() -> Result<(Self, Vec<Session>), String> {
        let dir = data_dir();
        if override_dir().is_none() {
            migrate(&dir).map_err(|e| format!("Cannot move AgentSessions data to Simul. {e}"))?;
        }
        Self::open_in(dir)
    }

    fn open_in(dir: PathBuf) -> Result<(Self, Vec<Session>), String> {
        if !dir.is_absolute() {
            return Err("Use an absolute path for SIMUL_DATA_DIR.".into());
        }
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .map_err(|e| format!("Cannot create {}. {e}", dir.display()))?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .mode(0o600)
            .open(dir.join("sessions.lock"))
            .map_err(|e| format!("Cannot open the sessions lock. {e}"))?;
        if !lock.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("The sessions lock is not a regular file.".into());
        }
        lock.try_lock()
            .map_err(|e| format!("Cannot lock {}. {e}", dir.display()))?;
        let lock = StoreLock(lock);
        let bytes = read(&dir.join("sessions.json"))?;
        let (sessions, recovered) = match bytes.as_deref().map(decode).transpose() {
            Ok(Some(sessions)) => (sessions, false),
            Err(error @ LoadError::Unsupported(_)) => return Err(error.message()),
            primary => match read(&dir.join("sessions.json.prev"))? {
                Some(backup) => {
                    let sessions = decode(&backup).map_err(|e| {
                        format!("Cannot recover sessions from the backup. {}", e.message())
                    })?;
                    (sessions, true)
                }
                None => {
                    primary.map_err(|e| format!("Cannot read sessions.json. {}", e.message()))?;
                    (Vec::new(), false)
                }
            },
        };
        let current = Mutex::new(Revision { bytes, recovered });
        Ok((
            Self {
                dir,
                _lock: lock,
                current,
            },
            sessions,
        ))
    }

    pub fn save(&self, sessions: &[Session]) -> Result<(), String> {
        let mut current = self
            .current
            .lock()
            .map_err(|_| "Session store unavailable")?;
        validate_ids(sessions)?;
        let bytes = serde_json::to_vec_pretty(&Snapshot {
            version: VERSION,
            sessions,
        })
        .map_err(|e| e.to_string())?;
        if current.bytes.as_ref() == Some(&bytes) {
            return Ok(());
        }
        let path = self.dir.join("sessions.json");
        // Older versions do not take the lock. Refuse to replace another writer's work.
        if read(&path)? != current.bytes {
            return Err("Session data changed outside Simul. Reopen Simul to load it.".into());
        }
        // boffin: after recovery, the backup is the only known good copy.
        if !current.recovered
            && let Some(previous) = &current.bytes
        {
            write_atomic(&self.dir.join("sessions.json.prev"), previous)
                .map_err(|e| format!("Cannot save the previous sessions. {e}"))?;
        }
        write_atomic(&path, &bytes).map_err(|e| format!("Cannot save sessions.json. {e}"))?;
        *current = Revision {
            bytes: Some(bytes),
            recovered: false,
        };
        Ok(())
    }
}
