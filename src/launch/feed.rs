//! Follow only the live conversation. Never save transcript text in Simul.
use super::{conversations, store, test_mode};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

mod events;
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub enum Notice {
    Approval(String),
    Question(String),
    Issue(String),
}

impl Notice {
    pub fn text(&self) -> &str {
        match self {
            Self::Approval(s) | Self::Question(s) | Self::Issue(s) => s,
        }
    }

    pub fn waiting(&self) -> bool {
        !matches!(self, Self::Issue(_))
    }

    pub fn reply(text: &str) -> Option<Self> {
        let line = text.lines().rev().map(str::trim).find(|s| !s.is_empty())?;
        let plain = compact(line);
        if plain.ends_with('?') {
            return Some(Self::Question(plain));
        }
        let lower = plain.to_ascii_lowercase();
        let summary = lower.trim_start_matches(['-', '•', ' ']);
        let failed = [
            "build failed",
            "deploy failed",
            "deployment failed",
            "checks failed",
            "test failed",
            "tests failed",
        ]
        .iter()
        .any(|phrase| summary.starts_with(phrase));
        let failures = summary
            .split_whitespace()
            .next()
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(|count| count > 0)
            && [" test failed", " tests failed", " checks failed"]
                .iter()
                .any(|phrase| summary.contains(phrase));
        (failed || failures).then_some(Self::Issue(plain))
    }
}

fn compact(text: &str) -> String {
    text.chars()
        .take(240)
        .filter(|c| !c.is_control() || c.is_whitespace())
        .collect::<String>()
        .replace("**", "")
        .replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    pub agents: BTreeMap<String, String>,
    pub shells: BTreeMap<String, String>,
    pub notice: Option<Notice>,
}

#[derive(Default)]
pub struct Feed {
    path: Option<PathBuf>,
    offset: u64,
    since_ms: i64,
    codex: bool,
    report: Report,
    question_id: Option<String>,
    shell_names: BTreeMap<String, String>,
}

impl Feed {
    pub fn new(codex: bool, since: f64) -> Self {
        Self {
            codex,
            since_ms: (since * 1000.) as i64,
            ..Self::default()
        }
    }

    pub fn connected(&self) -> bool {
        self.path.is_some()
    }

    pub fn has_tool_question(&self) -> bool {
        self.question_id.is_some()
    }

    pub fn connect(&mut self, id: &str) {
        if !conversations::valid_id(id) {
            return;
        }
        self.path = if test_mode() {
            Some(store::data_dir().join(format!("{id}.jsonl")))
        } else if self.codex {
            std::env::home_dir().and_then(|home| conversations::rollout(&home.join(".codex"), id))
        } else {
            conversations::projects()
                .and_then(|dir| conversations::claude_transcript(&dir, id).ok().flatten())
        };
    }

    // Bound the initial tail and each read. A partial final line belongs to
    // the next poll. Large records (images, model inputs) can be skipped.
    pub fn poll(&mut self) -> Option<Report> {
        const LIMIT: u64 = 512 * 1024;
        let path = self.path.as_ref()?;
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() == self.offset {
            return None;
        }
        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .ok()?;
        let old = self.report.clone();
        if meta.len() < self.offset {
            self.offset = 0;
            self.report = Report::default();
            self.shell_names.clear();
            self.question_id = None;
        }
        let start = if self.offset == 0 {
            meta.len().saturating_sub(LIMIT)
        } else {
            self.offset
        };
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut bytes = Vec::new();
        file.take(LIMIT).read_to_end(&mut bytes).ok()?;
        self.offset = start;
        for line in bytes.split_inclusive(|c| *c == b'\n') {
            if !line.ends_with(b"\n") {
                if line.len() as u64 == LIMIT {
                    self.offset += LIMIT;
                }
                break;
            }
            self.offset += line.len() as u64;
            let Ok(record) = serde_json::from_slice::<Value>(line) else {
                continue;
            };
            let Some(time) = record["timestamp"]
                .as_str()
                .and_then(|v| v.parse::<jiff::Timestamp>().ok())
            else {
                continue;
            };
            if time.as_millisecond() < self.since_ms {
                continue;
            }
            if self.codex {
                self.codex_event(&record)
            } else {
                self.claude_event(&record)
            }
        }
        (self.report != old).then(|| self.report.clone())
    }
}
