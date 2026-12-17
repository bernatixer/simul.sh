use super::*;

fn make_sessions() -> (Model, [String; 4]) {
    let sessions = ["a", "b", "c", "d"].map(|name| Session::new(name, "/tmp", "shell", false));
    let ids = sessions.each_ref().map(|s| s.id.clone());
    (Model::new(sessions.into()), ids)
}

fn labels(list: Vec<&Session>) -> Vec<&str> {
    list.into_iter().map(|s| s.title.as_str()).collect()
}

#[test]
fn folders_use_first_awake_member_and_hide_only_when_grouped() {
    let (mut model, [a, b, c, d]) = make_sessions();
    for id in [&a, &c] {
        model.get_mut(id).unwrap().folder_id = Some("one".into());
    }
    model.get_mut(&d).unwrap().folder_id = Some("alone".into());
    assert_eq!(model.shown_folders(), HashSet::from(["one".into()]));
    assert_eq!(labels(model.sidebar_order()), ["a", "c", "b", "d"]);
    assert_eq!(model.folder_title("one"), "a");
    model.collapsed.insert("one".into());
    assert_eq!(labels(model.slots()), ["b", "d"]);
    assert!(model.rename_folder("one", "  Widgets  "));
    assert_eq!(model.folder_title("one"), "Widgets");
    assert!(model.sleep(&a));
    assert_eq!(model.selected, Some(b.clone()));
    assert_eq!(labels(model.slots()), ["b", "c", "d"]);
    assert_eq!(labels(model.sleeping()), ["a"]);
    assert!(model.select(&a));
    assert!(model.sleeping().is_empty());
    assert_eq!(model.previous(), Some(b.as_str()));
    assert!(model.rename_folder("one", "   "));
    assert_eq!(model.folder_title("one"), "a");
    assert_eq!(labels(model.slots()), ["b", "d"]);
}

#[test]
fn drag_moves_a_group_or_a_single_member() {
    let (mut model, [a, b, c, d]) = make_sessions();
    assert!(model.join(&c, &a));
    assert_eq!(labels(model.sidebar_order()), ["a", "c", "b", "d"]);
    assert!(model.reorder(&a, &b));
    assert_eq!(labels(model.sidebar_order()), ["b", "a", "c", "d"]);
    assert!(model.move_in_folder(&a, &c));
    assert!(!model.move_in_folder(&c, &d));
    assert_eq!(labels(model.sidebar_order()), ["b", "c", "a", "d"]);
    assert!(model.join(&d, &c));
    assert!(model.leave_folder(&a, true));
    assert_eq!(labels(model.sidebar_order()), ["b", "a", "c", "d"]);
    assert!(model.join(&c, &b));
    assert_eq!(labels(model.sidebar_order()), ["b", "c", "a", "d"]);
    assert!(model.leave_folder(&c, false));
    assert_eq!(labels(model.sidebar_order()), ["b", "c", "a", "d"]);
    assert!(model.shown_folders().is_empty());
    assert!(!model.reorder(&c, &c));
    assert!(!model.join("missing", &a));
}

#[test]
fn inserting_a_session_inherits_a_folder_name_kept_on_another_member() {
    let (mut model, [a, b, _, _]) = make_sessions();
    assert!(model.join(&b, &a));
    let folder = model.get(&b).unwrap().folder_id.clone().unwrap();
    model.get_mut(&a).unwrap().folder_title = Some("Projects".into());
    assert!(model.insert(Session::new("x", "/tmp", "shell", false), Some(&b)));
    assert!(model.delete(&a));
    assert_eq!(model.folder_title(&folder), "Projects");
}

#[test]
fn selection_and_folder_insertion_preserve_identity_across_archive_sleep_and_delete() {
    let (mut model, [a, b, c, d]) = make_sessions();
    let fresh = Session::new("", "/tmp/bugs", "claude", false);
    let id = fresh.id.clone();
    assert!(model.insert(fresh.clone(), Some(&a)));
    assert!(!model.insert(fresh, None));
    assert_eq!(model.selected.as_ref(), Some(&id));
    assert_eq!(model.previous(), Some(a.as_str()));
    assert_eq!(labels(model.sidebar_order()), ["a", "bugs", "b", "c", "d"]);
    assert!(!model.select(&b));
    assert_eq!(model.previous(), Some(id.as_str()));
    assert!(model.sleep(&b));
    assert!(model.archive(&b, true));
    assert!(model.sleeping().is_empty());
    assert!(model.archive(&id, true));
    model.get_mut(&id).unwrap().archived_at = Some(now() + 1.);
    assert_eq!(labels(model.archived()), ["bugs", "b"]);
    assert!(!model.sleep(&b));
    assert!(model.archive(&id, false));
    assert_eq!(labels(model.sidebar_order()), ["a", "bugs", "c", "d"]);
    for id in [&id, &a, &b, &c, &d] {
        assert!(model.delete(id));
    }
    assert!(model.selected.is_none());
    assert!(model.previous().is_none());
    assert!(!model.delete("missing"));
}

#[test]
fn session_defaults_renaming_and_launch_pins() {
    let mut claude = Session::new("   ", "/tmp/repo", "claude", false);
    assert_eq!(claude.title, "repo");
    assert_eq!(claude.title_origin, TitleOrigin::Placeholder);
    assert!(claude.rename(" repo  "));
    assert_eq!(claude.title_origin, TitleOrigin::Provided);
    assert!(!claude.rename("repo"));
    assert!(!claude.rename("\n"));
    claude.record_launch();
    assert_eq!(
        claude.agent_session_id,
        Some(claude.id.to_ascii_lowercase())
    );
    claude.agent_session_id = Some("existing".into());
    claude.record_launch();
    assert_eq!(claude.agent_session_id.as_deref(), Some("existing"));
    for agent in ["shell", "unknown"] {
        let session = Session::new("x", "/tmp", agent, true);
        assert!(!session.skip_permissions);
    }
}
