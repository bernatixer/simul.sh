use super::{probe, test_mode};
use serde::Deserialize;
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub(super) fn valid_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

pub(super) fn projects() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join(".claude/projects"))
}

// Claude's directory encoding can change. Find the exact transcript by name.
pub(super) fn claude_transcript(projects: &Path, id: &str) -> io::Result<Option<PathBuf>> {
    if !valid_id(id) {
        return Err(io::Error::other("Invalid Claude conversation ID."));
    }
    let entries = match fs::read_dir(projects) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let file = format!("{id}.jsonl");
    for entry in entries {
        let folder = entry?;
        if !folder.file_type()?.is_dir() {
            continue;
        }
        let path = folder.path().join(&file);
        match path.symlink_metadata() {
            Ok(meta) if meta.is_file() => return Ok(Some(path)),
            Ok(_) => return Err(io::Error::other("The transcript is not a regular file.")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

pub fn claude_last_reply(id: &str) -> Option<String> {
    if test_mode() {
        return None;
    }
    let path = claude_transcript(&projects()?, id).ok()??;
    last_reply(&path)
}

pub(super) fn last_reply(path: &Path) -> Option<String> {
    const LIMIT: u64 = 256 * 1024;
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let size = file.metadata().ok()?.len();
    let start = size.saturating_sub(LIMIT);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::with_capacity(size.min(LIMIT) as usize);
    file.take(LIMIT).read_to_end(&mut bytes).ok()?;
    let mut lines = bytes.split(|&b| b == b'\n');
    if start > 0 {
        lines.next();
    } // the first line can be a partial record
    for line in lines.rev() {
        let Ok(record) = serde_json::from_slice::<serde_json::Value>(line) else {
            continue;
        };
        if record["type"] != "assistant" {
            continue;
        }
        let Some(blocks) = record["message"]["content"].as_array() else {
            continue;
        };
        let text = blocks
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let plain = text
            .replace("**", "")
            .replace('`', "")
            .split_whitespace()
            .filter(|w| !w.chars().all(|c| c == '#'))
            .collect::<Vec<_>>()
            .join(" ");
        if plain.chars().count() > 240 {
            let mut result = plain.chars().take(239).collect::<String>();
            result.push('…');
            return Some(result);
        }
        if !plain.is_empty() {
            return Some(plain);
        }
    }
    None
}

pub fn codex_thread_id(cwd: &str, since: f64, claimed: &HashSet<String>) -> Option<String> {
    if test_mode() {
        return None;
    }
    find_thread(&std::env::home_dir()?.join(".codex"), cwd, since, claimed)
}

pub(super) fn find_thread(
    dir: &Path,
    cwd: &str,
    since: f64,
    claimed: &HashSet<String>,
) -> Option<String> {
    if !since.is_finite() || since <= 0. || !Path::new(cwd).is_absolute() || cwd.contains('\0') {
        return None;
    }
    let cwd = cwd.replace('\'', "''");
    let since_ms = (since * 1000.).floor() as i64;
    let sql = format!(
        "SELECT id FROM threads WHERE cwd = '{cwd}' \
        AND COALESCE(created_at_ms, created_at * 1000) >= {since_ms} \
        AND source = 'cli' AND first_user_message != ''"
    );
    let response = query(dir, &sql)?;
    #[derive(Deserialize)]
    struct Thread {
        id: String,
    }
    let rows = serde_json::from_slice::<Vec<Thread>>(&response).ok()?;
    let mut matches = rows
        .into_iter()
        .map(|t| t.id)
        .filter(|id| !claimed.iter().any(|other| other.eq_ignore_ascii_case(id)));
    // boffin: an ambiguous match must never bind a session to a different conversation.
    let id = matches.next()?;
    (valid_id(&id) && matches.next().is_none()).then_some(id)
}

fn query(dir: &Path, sql: &str) -> Option<Vec<u8>> {
    let (_, db) = fs::read_dir(dir.canonicalize().ok()?)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let version = name
                .strip_prefix("state_")?
                .strip_suffix(".sqlite")?
                .parse::<u64>()
                .ok()?;
            Some((version, entry.path()))
        })
        .max_by_key(|(version, _)| *version)?;
    let mut cmd = Command::new("/usr/bin/sqlite3");
    cmd.args([
        "-batch",
        "-readonly",
        "-safe",
        "-nofollow",
        "-init",
        "/dev/null",
        "-json",
    ])
    .arg(&db)
    .arg(sql);
    probe::output(&mut cmd, Duration::from_secs(3)).ok()
}

// The CLI abbreviates UUIDs in terminal titles. Only use a unique match,
// and never use this hint to choose a conversation for resume.
pub(super) fn rollout(dir: &Path, prefix: &str) -> Option<PathBuf> {
    if !(24..=36).contains(&prefix.len())
        || !prefix.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
    {
        return None;
    }
    let sql = format!(
        "SELECT id, rollout_path FROM threads WHERE id GLOB '{prefix}*' AND source = 'cli' LIMIT 2"
    );
    #[derive(Deserialize)]
    struct Row {
        id: String,
        rollout_path: PathBuf,
    }
    let rows: Vec<Row> = serde_json::from_slice(&query(dir, &sql)?).ok()?;
    let [row] = rows.as_slice() else { return None };
    let path = row.rollout_path.canonicalize().ok()?;
    (path.starts_with(dir.join("sessions").canonicalize().ok()?)
        && path
            .file_name()?
            .to_str()?
            .ends_with(&format!("-{}.jsonl", row.id)))
    .then_some(path)
}
