use super::conversations::{claude_transcript, find_thread, last_reply};
use super::*;
use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use uuid::Uuid;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("simul-launch-{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn login_values_are_allowlisted_and_resolve_only_absolute_executables() {
    for name in ["HOME", "USER", "SHELL", "LC_CTYPE", "TMPDIR"] {
        assert!(keep_variable(name));
    }
    for name in [
        "SIMUL_DATA_DIR",
        "CLAUDE_CODE_CHILD_SESSION",
        "CLAUDE_CODE_SESSION_ID",
        "TERM_PROGRAM",
        "CODEX_THREAD_ID",
    ] {
        assert!(!keep_variable(name));
    }
    let dir = Fixture::new();
    let path = dir.0.join("codex");
    fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
    assert!(!is_executable(&path));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let input = format!(
        "rc noise\0PATH=.:bin::{}:\0LANG=C\0TMUX=1\0OTHER=a\nEDITOR=bad\0",
        dir.0.display()
    );
    let environment = shell_environment(input.as_bytes());
    assert_eq!(environment.len(), 2);
    assert_eq!(environment["PATH"], dir.0.to_str().unwrap());
    assert_eq!(
        absolute_path_entries("::."),
        "/usr/bin:/bin:/usr/sbin:/sbin"
    );
    let mut login = Login {
        shell: "/bin/sh".into(),
        environment,
    };
    assert_eq!(executable("shell", &login).unwrap(), Path::new("/bin/sh"));
    assert_eq!(executable("codex", &login).unwrap(), path);
    assert!(executable("../codex", &login).is_err());
    login.shell = "relative".into();
    assert!(executable("shell", &login).is_err());
}

#[test]
fn malformed_sessions_fail_before_login_or_execution() {
    let mut session = Session::new("one", "/tmp", "shell", false);
    assert!(validate(&session, "").is_ok());
    assert!(validate(&session, "a\0b").is_err());
    session.is_archived = true;
    assert!(validate(&session, "").is_err());
    session.is_archived = false;
    session.slept_at = Some(1.);
    assert!(validate(&session, "").is_err());
    session.slept_at = None;
    for agent in ["", "legacy", "../codex", "/bin/sh"] {
        session.agent_id = agent.into();
        assert!(validate(&session, "").is_err());
    }
    session.agent_id = "codex".into();
    for path in ["", "relative", "/bin/sh", "/tmp\0file"] {
        session.working_directory = path.into();
        assert!(validate(&session, "").is_err());
    }
}

#[test]
fn argument_parser_and_transport_quote_every_word() {
    let words = split_arguments(r#"--name "my agent" -c 'a b' a\ b "x\"y" '' "Bob's" '$HOME' '#'"#)
        .unwrap();
    assert_eq!(
        words,
        [
            "--name", "my agent", "-c", "a b", "a b", "x\"y", "", "Bob's", "$HOME", "#"
        ]
    );
    assert!(split_arguments("bad\\").is_err());
    assert!(split_arguments("\"open").is_err());
    let encoded = words.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" ");
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", &format!("/usr/bin/printf '%s\\n' {encoded}")]);
    let result = probe::output(&mut cmd, Duration::from_secs(2)).unwrap();
    assert_eq!(result, format!("{}\n", words.join("\n")).as_bytes());
}

#[test]
fn only_existing_claude_conversations_resume() {
    let root = Fixture::new();
    let projects = &root.0;
    let mut session = Session::new("one", "/tmp", "claude", false);
    session.record_launch();
    let id = session.agent_session_id.clone().unwrap();
    assert_eq!(
        arguments(&session, "", Some(projects)).unwrap(),
        ["--session-id", &id]
    );
    fs::create_dir(projects.join("encoded")).unwrap();
    let path = projects.join(format!("encoded/{id}.jsonl"));
    fs::write(&path, "{}").unwrap();
    assert_eq!(
        arguments(&session, "", Some(projects)).unwrap(),
        ["--resume", &id]
    );
    session.skip_permissions = true;
    assert_eq!(
        arguments(&session, "--model opus", Some(projects)).unwrap(),
        [
            "--model",
            "opus",
            "--dangerously-skip-permissions",
            "--resume",
            &id
        ]
    );
    assert!(claude_transcript(projects, "../x").is_err());
    session.agent_session_id = Some("--resume".into());
    assert!(arguments(&session, "", Some(projects)).is_err());
}

#[test]
fn claude_reply_is_the_latest_text_in_a_bounded_tail() {
    let dir = Fixture::new();
    let path = dir.0.join("transcript.jsonl");
    let reply = r###"{"type":"assistant","message":{"content":[{"type":"text","text":"## Done\n**Fixed** the `test`."}]}}
{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash"}]}}
{"type":"user","message":{"content":[{"type":"text","text":"ignore"}]}}
bad json"###;
    fs::write(&path, format!("{}\n{reply}", "x".repeat(300000))).unwrap();
    assert_eq!(last_reply(&path).as_deref(), Some("Done Fixed the test."));
    fs::write(&path, format!("{reply}\n{}", "x".repeat(300000))).unwrap();
    assert_eq!(last_reply(&path), None);
}

#[test]
fn codex_uses_an_exact_id_and_never_uses_last() {
    let mut session = Session::new("one", "/tmp", "codex", false);
    session.record_launch();
    let fresh = arguments(&session, "", None).unwrap();
    assert_eq!(fresh.len(), 8);
    assert_eq!(fresh[1], r#"tui.terminal_title=["run-state","thread-id"]"#);
    assert!(
        !fresh
            .iter()
            .any(|a| a.contains("dangerous") || a == "resume")
    );
    session.agent_session_id = Some("thread-123".into());
    session.skip_permissions = true;
    let resumed = arguments(&session, r#"--model "example name""#, None).unwrap();
    assert_eq!(
        resumed[8..],
        [
            "--model",
            "example name",
            "--dangerously-bypass-approvals-and-sandbox",
            "resume",
            "thread-123"
        ]
    );
    session.agent_session_id = Some("--last".into());
    assert!(arguments(&session, "", None).is_err());
}

#[test]
fn codex_discovery_rejects_ambiguous_threads_and_filters_metadata() {
    let dir = Fixture::new();
    fs::write(dir.0.join("state_9.sqlite"), b"").unwrap();
    let db = dir.0.join("state_10.sqlite");
    let sql = "CREATE TABLE threads(id TEXT, cwd TEXT, created_at INTEGER, created_at_ms INTEGER, source TEXT, first_user_message TEXT);
        INSERT INTO threads VALUES ('old','/Bob''s',1,1000,'cli','hi'),
            ('other','/q',5,5000,'cli','hi'),('empty','/Bob''s',6,6000,'cli',''),
            ('agent','/Bob''s',6,6500,'subagent','hi'),('claimed','/Bob''s',7,NULL,'cli','hi'),
            ('mine','/Bob''s',8,8250,'cli','hi');";
    let status = Command::new("/usr/bin/sqlite3")
        .args(["-batch", "-init", "/dev/null"])
        .arg(db)
        .arg(sql)
        .status()
        .unwrap();
    assert!(status.success());
    let claimed = HashSet::from(["CLAIMED".to_owned()]);
    assert_eq!(
        find_thread(&dir.0, "/Bob's", 2., &claimed).as_deref(),
        Some("mine")
    );
    assert_eq!(find_thread(&dir.0, "/Bob's", 2., &HashSet::new()), None);
    assert_eq!(
        find_thread(&dir.0, "/Bob's", 8.25, &HashSet::new()).as_deref(),
        Some("mine")
    );
    assert_eq!(find_thread(&dir.0, "/Bob's", 8.3, &claimed), None);
    assert_eq!(find_thread(&dir.0, "/Bob's", f64::NAN, &claimed), None);
    assert_eq!(find_thread(&dir.0, "/Bob's", 0., &claimed), None);
    assert_eq!(find_thread(&dir.0, "relative", 2., &claimed), None);
    assert_eq!(find_thread(&dir.0, "/Bob's\0bad", 2., &claimed), None);
}

#[test]
fn probe_rejects_bad_exit_and_bounds_both_silence_and_a_closed_pipe() {
    let mut bad = Command::new("/bin/sh");
    bad.args(["-c", "echo partial; exit 1"]);
    assert!(probe::output(&mut bad, Duration::from_secs(2)).is_err());
    for program in ["exec /bin/sleep 2", "exec 1>&-; exec /bin/sleep 2"] {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", program]);
        let error = probe::output(&mut cmd, Duration::from_millis(25)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::TimedOut);
    }
}

#[test]
fn codex_rollout_requires_a_unique_cli_thread_inside_sessions() {
    let dir = Fixture::new();
    let root = dir.0.join("sessions");
    fs::create_dir(&root).unwrap();
    let prefix = "01a2a852-7519-79a1-b36e-4cce5";
    let db = dir.0.join("state_5.sqlite");
    let query = |sql: &str| {
        assert!(
            Command::new("/usr/bin/sqlite3")
                .arg(&db)
                .arg(sql)
                .status()
                .unwrap()
                .success()
        );
    };
    query("CREATE TABLE threads(id TEXT,source TEXT,rollout_path TEXT)");
    for n in 0..2 {
        let id = format!("{prefix}000000{n}");
        let path = root.join(format!("rollout-{id}.jsonl"));
        fs::write(&path, "").unwrap();
        query(&format!(
            "INSERT INTO threads VALUES ('{id}','cli','{}')",
            path.display()
        ));
        assert_eq!(
            conversations::rollout(&dir.0, &id),
            Some(path.canonicalize().unwrap())
        );
    }
    assert_eq!(conversations::rollout(&dir.0, prefix), None);
    assert_eq!(conversations::rollout(&dir.0, "01a*"), None);
    query("UPDATE threads SET rollout_path='/tmp/other.jsonl'");
    assert_eq!(
        conversations::rollout(&dir.0, &format!("{prefix}0000000")),
        None
    );
}
