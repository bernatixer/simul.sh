use super::*;
use crate::model::TitleOrigin;
use std::os::unix::fs::PermissionsExt;

const SWIFT: &str = r#"{
    "version": 1,
    "sessions": [{
        "id": "4BD28394-C31E-4CBD-8120-B4878784E459",
        "title": "Résumé",
        "titleOrigin": "prompt",
        "workingDirectory": "\/tmp\/Bob's project",
        "agentID": "claude",
        "isArchived": false,
        "sortOrder": 3,
        "createdAt": "2026-10-04T03:59:59Z",
        "lastOpenedAt": "2026-10-05T05:30:44Z",
        "skipPermissions": true,
        "agentSessionID": "d0096640-c821-45d0-b401-d07b89af8079",
        "lastLaunchedAt": "2026-10-05T05:30:45Z",
        "sleptAt": "2026-10-05T05:30:47Z",
        "folderID": "AB924299-7FAF-4FCD-B4A0-04C61DAA728F",
        "folderTitle": "Widgets"
    }]
}"#;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("simul-store-{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn open(&self) -> Result<(Store, Vec<Session>), String> {
        Store::open_in(self.0.clone())
    }

    fn primary(&self) -> PathBuf {
        self.0.join("sessions.json")
    }
    fn backup(&self) -> PathBuf {
        self.0.join("sessions.json.prev")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn round_trips_swift_v1_keys_dates_and_conversation_identity() {
    let dir = Fixture::new();
    fs::write(dir.primary(), SWIFT).unwrap();
    let (store, sessions) = dir.open().unwrap();
    assert_eq!(sessions[0].title_origin, TitleOrigin::Prompt);
    assert_eq!(sessions[0].working_directory, "/tmp/Bob's project");
    store.save(&sessions).unwrap();
    let encoded = fs::read(dir.primary()).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&encoded).unwrap(),
        serde_json::from_str::<serde_json::Value>(SWIFT).unwrap()
    );
    assert_eq!(fs::read_to_string(dir.backup()).unwrap(), SWIFT);
    assert_eq!(
        fs::metadata(dir.primary()).unwrap().permissions().mode() & 0o777,
        0o600
    );
    store.save(&sessions).unwrap();
    assert_eq!(fs::read_to_string(dir.backup()).unwrap(), SWIFT);
}

#[test]
fn older_files_keep_names_and_never_grant_skip_permissions() {
    let dir = Fixture::new();
    let mut snapshot: serde_json::Value = serde_json::from_str(SWIFT).unwrap();
    let fields = snapshot["sessions"][0].as_object_mut().unwrap();
    for key in [
        "skipPermissions",
        "titleOrigin",
        "agentSessionID",
        "sleptAt",
        "folderID",
        "folderTitle",
        "lastLaunchedAt",
    ] {
        fields.remove(key);
    }
    fields["id"] = serde_json::json!("4bd28394-c31e-4cbd-8120-b4878784e459");
    fs::write(dir.primary(), snapshot.to_string()).unwrap();
    let (_, sessions) = dir.open().unwrap();
    assert_eq!(sessions[0].title_origin, TitleOrigin::Provided);
    assert_eq!(sessions[0].title, "Résumé");
    assert_eq!(sessions[0].id, "4BD28394-C31E-4CBD-8120-B4878784E459");
    assert!(!sessions[0].skip_permissions);
    assert!(sessions[0].is_active());
}

#[test]
fn swift_optional_defaults_accept_null_and_reject_mistyped_flags() {
    let mut snapshot: serde_json::Value = serde_json::from_str(SWIFT).unwrap();
    snapshot["sessions"][0]["titleOrigin"] = serde_json::Value::Null;
    snapshot["sessions"][0]["skipPermissions"] = serde_json::Value::Null;
    let contents: Contents = serde_json::from_value(snapshot.clone()).unwrap();
    assert_eq!(contents.sessions[0].title_origin, TitleOrigin::Provided);
    assert!(!contents.sessions[0].skip_permissions);
    snapshot["sessions"][0]["skipPermissions"] = serde_json::json!("true");
    assert!(serde_json::from_value::<Contents>(snapshot).is_err());
}

#[test]
fn missing_files_start_empty_and_saves_rotate_valid_copies_only() {
    let dir = Fixture::new();
    let (store, mut sessions) = dir.open().unwrap();
    assert!(sessions.is_empty());
    sessions.push(Session::new("one", "/tmp", "shell", false));
    store.save(&sessions).unwrap();
    assert!(!dir.backup().exists());
    let first = fs::read(dir.primary()).unwrap();
    sessions.push(Session::new("two", "/tmp", "shell", false));
    store.save(&sessions).unwrap();
    drop(store);
    assert_eq!(fs::read(dir.backup()).unwrap(), first);
    fs::write(dir.primary(), b"{").unwrap();
    let (recovered, mut saved) = dir.open().unwrap();
    assert_eq!(saved.len(), 1);
    saved[0].title = "recovered".into();
    recovered.save(&saved).unwrap();
    drop(recovered);
    assert_eq!(fs::read(dir.backup()).unwrap(), first);
    assert_eq!(dir.open().unwrap().1[0].title, "recovered");
    fs::remove_file(dir.primary()).unwrap();
    assert_eq!(dir.open().unwrap().1[0].title, "one");
}

#[test]
fn rejects_future_versions_corruption_and_duplicate_ids() {
    let dir = Fixture::new();
    fs::write(dir.primary(), r#"{"version":2,"sessions":"future"}"#).unwrap();
    fs::write(dir.backup(), SWIFT).unwrap();
    assert!(dir.open().is_err());
    fs::write(dir.primary(), "{").unwrap();
    fs::write(dir.backup(), "{").unwrap();
    assert!(dir.open().is_err());
    fs::remove_file(dir.backup()).unwrap();
    let mut snapshot: serde_json::Value = serde_json::from_str(SWIFT).unwrap();
    let copy = snapshot["sessions"][0].clone();
    snapshot["sessions"].as_array_mut().unwrap().push(copy);
    fs::write(dir.primary(), snapshot.to_string()).unwrap();
    assert!(dir.open().is_err());
    assert_eq!(
        fs::read_to_string(dir.primary()).unwrap(),
        snapshot.to_string()
    );
}

#[test]
fn locks_out_other_instances_and_stops_if_swift_saved_changes() {
    let dir = Fixture::new();
    let (store, _) = dir.open().unwrap();
    assert!(dir.open().is_err());
    fs::write(dir.primary(), SWIFT).unwrap();
    assert!(store.save(&[]).is_err());
    assert_eq!(fs::read_to_string(dir.primary()).unwrap(), SWIFT);
    drop(store);
    let (_store, sessions) = dir.open().unwrap();
    assert_eq!(sessions.len(), 1);
}

#[test]
fn a_link_to_unrelated_data_is_never_used_as_a_store() {
    let dir = Fixture::new();
    fs::write(dir.backup(), SWIFT).unwrap();
    std::os::unix::fs::symlink(dir.backup(), dir.primary()).unwrap();
    assert!(dir.open().is_err());
    assert_eq!(fs::read_to_string(dir.backup()).unwrap(), SWIFT);
    fs::remove_file(dir.primary()).unwrap();
    fs::remove_file(dir.0.join("sessions.lock")).unwrap();
    std::os::unix::fs::symlink(dir.backup(), dir.0.join("sessions.lock")).unwrap();
    assert!(dir.open().is_err());
    assert!(Store::open_in("relative".into()).is_err());
}

#[test]
fn legacy_folder_moves_once_without_overwriting() {
    let dir = Fixture::new();
    let legacy = dir.0.join("AgentSessions");
    let current = dir.0.join("Simul");
    fs::create_dir(&legacy).unwrap();
    fs::write(legacy.join("sessions.json"), "old").unwrap();
    migrate(&current).unwrap();
    assert!(!legacy.exists());
    fs::create_dir(&legacy).unwrap();
    fs::write(legacy.join("sessions.json"), "stale").unwrap();
    migrate(&current).unwrap();
    assert_eq!(
        fs::read_to_string(current.join("sessions.json")).unwrap(),
        "old"
    );
    assert!(legacy.exists());
}
