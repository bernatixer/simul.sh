//! Plan limits come from each provider's CLI. All calls run on a worker thread.
use crate::launch::{
    probe::{self, Probe},
    test_mode, usage_command,
};
use crate::model::now;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::process::Command;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct UsageWindow {
    pub label: String,
    pub percent: f64,
    pub resets_at: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentUsage {
    pub agent_id: String,
    pub windows: Vec<UsageWindow>,
    pub updated_at: Option<f64>,
}

pub fn refresh(agent_id: &str) -> Option<AgentUsage> {
    let mut command = usage_command(agent_id)?;
    match agent_id {
        "codex" => codex(&mut command),
        "claude" => {
            command.args(["-p", "--safe-mode", "--no-session-persistence", "/usage"]);
            probe::output(&mut command, Duration::from_secs(30)).ok()?;
            cached_claude()
        }
        _ => None,
    }
}

pub fn cached_claude() -> Option<AgentUsage> {
    if test_mode() {
        return None;
    }
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(std::env::home_dir()?.join(".claude.json"))
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    parse_claude(BufReader::new(file))
}

fn parse_claude(input: impl Read) -> Option<AgentUsage> {
    // Ignore the rest of the user's Claude configuration.
    #[derive(Deserialize)]
    struct Cache {
        #[serde(rename = "cachedUsageUtilization")]
        usage: Value,
    }
    let cache = serde_json::from_reader::<_, Cache>(input).ok()?.usage;
    let windows: Vec<_> = [("five_hour", "5h"), ("seven_day", "Week")]
        .into_iter()
        .filter_map(|(key, label)| {
            let w = &cache["utilization"][key];
            let percent = w["utilization"].as_f64()?;
            let resets_at = w["resets_at"]
                .as_str()
                .and_then(|s| s.parse::<jiff::Timestamp>().ok())
                .map(|t| t.as_nanosecond() as f64 / 1e9);
            Some(UsageWindow {
                label: label.to_owned(),
                percent,
                resets_at,
            })
        })
        .collect();
    (!windows.is_empty()).then(|| AgentUsage {
        agent_id: "claude".into(),
        windows,
        updated_at: cache["fetchedAtMs"].as_f64().map(|ms| ms / 1e3),
    })
}

fn window_label(minutes: u64) -> String {
    match minutes {
        10_080 => "Week".into(),
        m if m >= 1440 && m.is_multiple_of(1440) => format!("{}d", m / 1440),
        m if m >= 60 && m.is_multiple_of(60) => format!("{}h", m / 60),
        m => format!("{m}m"),
    }
}

fn parse_codex(result: &Value) -> Option<AgentUsage> {
    let limits = &result["rateLimits"];
    let windows: Vec<_> = ["primary", "secondary"]
        .into_iter()
        .filter_map(|key| {
            let w = &limits[key];
            Some(UsageWindow {
                label: window_label(w["windowDurationMins"].as_u64().unwrap_or_default()),
                percent: w["usedPercent"].as_f64()?,
                resets_at: w["resetsAt"].as_f64(),
            })
        })
        .collect();
    (!windows.is_empty()).then(|| AgentUsage {
        agent_id: "codex".into(),
        windows,
        updated_at: Some(now()),
    })
}

fn codex(cmd: &mut Command) -> Option<AgentUsage> {
    let mut child = Probe::start(cmd.arg("app-server"), Duration::from_secs(15), true).ok()?;
    let mut input = child.take_stdin()?;
    let init = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"clientInfo": {"name": "simul", "title": "Simul", "version": env!("CARGO_PKG_VERSION")}}
    });
    writeln!(input, "{init}").ok()?;
    let mut initialized = false;
    let mut lines = BufReader::new(child.take(2 * 1024 * 1024));
    let mut line = Vec::new();
    loop {
        line.clear();
        lines.read_until(b'\n', &mut line).ok()?;
        if !line.ends_with(b"\n") {
            return None;
        }
        let Ok(message) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        let expected = if initialized { 2 } else { 1 };
        if message.get("method").is_some() || message["id"].as_i64() != Some(expected) {
            continue;
        }
        if !message["result"].is_object() || !message["error"].is_null() {
            return None;
        }
        if initialized {
            return parse_codex(&message["result"]);
        }
        input
            .write_all(
                concat!(
                    "{\"jsonrpc\":\"2.0\",\"method\":\"initialized\"}\n",
                    "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"account/rateLimits/read\"}\n"
                )
                .as_bytes(),
            )
            .ok()?;
        initialized = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_windows_and_fractional_reset() {
        let sample = br#"{"cachedUsageUtilization":{"fetchedAtMs":1000000,"utilization":{
            "five_hour":{"utilization":12,"resets_at":null},
            "seven_day":{"utilization":31,"resets_at":"2026-10-04T03:59:59.649894+00:00"}}}}"#;
        let usage = parse_claude(&sample[..]).unwrap();
        assert_eq!(usage.updated_at, Some(1000.));
        assert_eq!(
            usage.windows[0],
            UsageWindow {
                label: "5h".into(),
                percent: 12.,
                resets_at: None
            }
        );
        assert_eq!(usage.windows[1].label, "Week");
        assert_eq!(usage.windows[1].percent, 31.);
        assert!(usage.windows[1].resets_at.unwrap().fract() > 0.6);
        assert!(parse_claude(&b"{}"[..]).is_none());
    }

    fn fake_server(program: &str) -> Option<AgentUsage> {
        codex(Command::new("/bin/sh").args(["-c", program]))
    }

    #[test]
    fn codex_ignores_notifications_and_matches_json_rpc_ids() {
        let usage = fake_server(r#"
            read -r init || exit 1
            case "$init" in *initialize*) ;; *) exit 1 ;; esac
            echo '{"method":"event","params":{"id":2}}'
            echo '{"id":1,"method":"serverRequest"}'
            echo '{"id": 1, "result": {}}'
            read -r ready || exit 1
            read -r query || exit 1
            case "$query" in *account/rateLimits/read*) ;; *) exit 1 ;; esac
            echo '{"id": 2, "result":{"rateLimits":{"primary":{"usedPercent":12,"windowDurationMins":300,"resetsAt":44},"secondary":{"usedPercent":3.5,"windowDurationMins":10080}}}}'
        "#).unwrap();
        assert_eq!(
            usage.windows[0],
            UsageWindow {
                label: "5h".into(),
                percent: 12.,
                resets_at: Some(44.)
            }
        );
        assert_eq!(
            usage.windows[1],
            UsageWindow {
                label: "Week".into(),
                percent: 3.5,
                resets_at: None
            }
        );
        assert!(usage.updated_at.is_some());
        assert_eq!(window_label(2880), "2d");
        assert_eq!(window_label(90), "90m");
    }

    #[test]
    fn no_usage_for_missing_limits_errors_or_truncated_frames() {
        assert!(parse_codex(&json!({"rateLimits":null})).is_none());
        assert!(fake_server(r#"read -r init; echo '{"id":1, "error":{"code":-1}}'"#).is_none());
        assert!(fake_server(r#"read -r init; printf '{"id":1, "result":{}}'"#).is_none());
    }
}
