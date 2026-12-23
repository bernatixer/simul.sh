use super::*;

pub struct Draft {
    pub id: String,
    pub title: String,
    pub working_directory: String,
    pub agent_id: String,
    pub skip_permissions: bool,
    pub parent: Option<String>,
}

pub struct Rename {
    pub id: String,
    pub folder: bool,
    pub field: Field,
}

#[derive(Clone, Debug)]
pub enum Action {
    ToggleSidebar,
    ToggleSleeping,
    ToggleLimits,
    Settings,
    Updates,
    New(bool),
    Select(String),
    Rename(String),
    RenameFolder(String),
    CopyPath(String),
    Reveal(String),
    Sleep(String),
    Archive(String),
    Delete(String),
    Collapse(String),
    Reorder(String, String),
    Join(String, String),
    MoveInFolder(String, String),
    LeaveFolder(String, bool),
    ChooseDirectory,
    Start(String),
    TogglePermissions,
    CancelDraft,
    FinishRename,
    CancelRename,
}

fn placeholder(directory: &str) -> &str {
    std::path::Path::new(directory)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled")
}

impl Simul {
    fn new_draft(&mut self, grouped: bool, window: &mut Window, cx: &mut Context<Self>) {
        let session = self
            .model
            .selected
            .as_deref()
            .and_then(|id| self.model.get(id));
        let working_directory = match self.prefs.directory_mode.as_str() {
            "home" => &self.home,
            "custom" if !self.prefs.custom_directory.is_empty() => &self.prefs.custom_directory,
            _ => session.map_or(&self.home, |s| &s.working_directory),
        }
        .clone();
        let parent = session
            .filter(|s| grouped && s.is_active())
            .map(|s| s.id.clone());
        let id = uuid::Uuid::new_v4().to_string().to_uppercase();
        self.draft_field = Some(Field::new(
            "",
            placeholder(&working_directory),
            &id,
            true,
            self.background,
            window,
            cx,
        ));
        self.draft = Some(Draft {
            id,
            working_directory,
            parent,
            title: String::new(),
            agent_id: self.prefs.agent.clone(),
            skip_permissions: self.prefs.skip_permissions,
        });
    }

    fn take_draft(&mut self, agent: &str) -> bool {
        if !model::AGENTS.iter().any(|(id, _)| *id == agent) {
            return false;
        }
        let Some(mut draft) = self.draft.take() else {
            return false;
        };
        if let Some(field) = self.draft_field.take() {
            draft.title = field.text();
        }
        let mut session = Session::new(
            &draft.title,
            &draft.working_directory,
            agent,
            draft.skip_permissions,
        );
        session.id = draft.id;
        self.prefs.agent = agent.into();
        mac::default_agent(agent);
        self.model.insert(session, draft.parent.as_deref())
    }

    fn end_rename(&mut self) -> bool {
        let Some(rename) = self.rename.take() else {
            return false;
        };
        let title = rename.field.text();
        if rename.folder {
            self.model.rename_folder(&rename.id, &title)
        } else {
            self.model.rename(&rename.id, &title)
        }
    }

    fn open_rename(
        &mut self,
        id: String,
        folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = if folder {
            if !self.model.shown_folders().contains(&id) {
                return;
            }
            self.model.folder_title(&id)
        } else {
            let Some(s) = self.model.sessions.iter().find(|s| s.id == id) else {
                return;
            };
            if s.is_archived {
                self.ui.show_archive();
            } else if s.slept_at.is_some() {
                self.prefs.sleeping_collapsed = false;
            } else if let Some(parent) = &s.folder_id {
                self.model.collapsed.remove(parent);
            }
            &s.title
        };
        self.prefs.sidebar_visible = true;
        self.rename = Some(Rename {
            field: Field::new(title, "", &id, false, self.sidebar_color, window, cx),
            id,
            folder,
        });
    }

    fn cycle(&mut self, back: bool) {
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        let agents = &model::AGENTS;
        let old = agents
            .iter()
            .position(|(id, _)| *id == draft.agent_id)
            .unwrap_or(0);
        let step = if back { agents.len() - 1 } else { 1 };
        draft.agent_id = agents[(old + step) % agents.len()].0.into();
    }

    fn close_request(&mut self, id: &str) -> bool {
        let Some(s) = self.model.get(id) else {
            return false;
        };
        if s.is_archived {
            return self.model.archive(id, false);
        }
        if self.prefs.confirm_close && s.agent_id != "shell" && self.terminals.contains_key(id) {
            mac::confirm(false, id);
            return false;
        }
        self.archive(id)
    }

    pub(crate) fn action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        use Action::*;
        let copy_path = matches!(&action, CopyPath(_));
        let mut save = false;
        let mut focus = false;
        if self.rename.is_some() && !matches!(&action, CancelRename | FinishRename | Reorder(..)) {
            save = self.end_rename();
            focus = true;
        }
        match action {
            ToggleSidebar => {
                self.ui.close_all();
                self.prefs.sidebar_visible = !self.prefs.sidebar_visible;
                mac::set_bool("sidebar.visible", self.prefs.sidebar_visible);
            }
            ToggleSleeping => {
                self.prefs.sleeping_collapsed = !self.prefs.sleeping_collapsed;
                mac::set_bool("sidebar.sleepingCollapsed", self.prefs.sleeping_collapsed);
            }
            ToggleLimits => {
                self.prefs.limits_collapsed = !self.prefs.limits_collapsed;
                mac::set_bool("sidebar.limitsCollapsed", self.prefs.limits_collapsed);
            }
            Settings => mac::settings(),
            Updates => mac::updates(),
            New(folder) => {
                self.ui.close_all();
                self.new_draft(folder, w, cx);
                focus = true;
            }
            ChooseDirectory => {
                if let Some(d) = &self.draft {
                    mac::choose(&d.working_directory);
                }
            }
            TogglePermissions => {
                if let Some(d) = &mut self.draft {
                    d.skip_permissions = !d.skip_permissions;
                }
            }
            Start(agent) => {
                save |= self.take_draft(&agent);
                focus = true;
            }
            CancelDraft => {
                self.draft = None;
                self.draft_field = None;
                focus = true;
            }
            Select(id) => {
                self.ui.close_all();
                if self.model.get(&id).is_some() {
                    self.draft = None;
                    self.draft_field = None;
                    save |= self.model.select(&id);
                    self.clear_attention(&id);
                    focus = true;
                }
            }
            Rename(id) => {
                self.open_rename(id, false, w, cx);
                focus = true;
            }
            RenameFolder(id) => {
                self.open_rename(id, true, w, cx);
                focus = true;
            }
            FinishRename => {
                save |= self.end_rename();
                focus = true;
            }
            CancelRename => {
                self.rename = None;
                focus = true;
            }
            CopyPath(id) | Reveal(id) => {
                if let Some(s) = self.model.get(&id) {
                    mac::file(&s.working_directory, copy_path);
                }
            }
            Delete(id) => {
                if self.model.get(&id).is_some() {
                    mac::confirm(true, &id);
                }
            }
            Archive(id) => {
                save |= self.close_request(&id);
                focus = true;
            }
            Sleep(id) => {
                if self.model.sleep(&id) {
                    self.stop(&id);
                    save = true;
                    focus = true;
                }
            }
            Collapse(folder) => {
                if !self.model.collapsed.remove(&folder) {
                    self.model.collapsed.insert(folder);
                }
            }
            Reorder(id, to) => {
                save |= self.model.reorder(&id, &to);
            }
            Join(id, to) => save |= self.model.join(&id, &to),
            MoveInFolder(id, to) => save |= self.model.move_in_folder(&id, &to),
            LeaveFolder(id, above) => save |= self.model.leave_folder(&id, above),
        }
        self.dirty |= save;
        if focus {
            self.reconcile(w, cx);
        }
        // Starting a terminal already saved its conversation ID and launch time.
        if save && self.dirty {
            self.save();
        }
        self.changed(cx);
    }

    pub(crate) fn command(
        &mut self,
        key: &str,
        value: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use Action::*;
        let selected = self.selected().map(|s| s.id.clone());
        let action = match key {
            "dev" if self.dev => return self.dev_commands(w, cx),
            "quit" => return mac::quit(),
            "select" => Some(Select(value)),
            "new" => Some(New(false)),
            "new-folder" => Some(New(true)),
            "sidebar" => Some(ToggleSidebar),
            "settings" => Some(Settings),
            "update-available" => {
                let version = (!value.is_empty()).then_some(value);
                if self.available_update != version {
                    self.available_update = version;
                    cx.notify();
                }
                return;
            }
            "settings-changed" => {
                let old = self.prefs.show_limits;
                self.prefs = Preferences::load();
                if self.prefs.show_limits && !old {
                    self.last_usage = None;
                    self.refresh_usage(cx);
                }
                if !self.prefs.notifications {
                    for id in &self.attention {
                        mac::notify(id, "", None);
                    }
                }
                None
            }
            "slot" => value
                .parse::<usize>()
                .ok()
                .and_then(|slot| slot.checked_sub(1))
                .and_then(|slot| self.model.slots().get(slot).map(|s| Select(s.id.clone()))),
            "previous" => {
                if self.is_draft() {
                    Some(CancelDraft)
                } else {
                    self.model.previous().map(|id| Select(id.into()))
                }
            }
            "archive" => selected.map(Archive),
            "close" if self.is_draft() => Some(CancelDraft),
            "close" if self.selected().is_some_and(|s| s.is_archived) => {
                self.model.active().first().map(|s| Select(s.id.clone()))
            }
            "close" => selected.map(Archive),
            "sleep" => selected.map(Sleep),
            "rename" => selected.map(Rename),
            "rename-done" => self
                .rename
                .as_ref()
                .filter(|r| r.id == value)
                .map(|_| FinishRename),
            "escape" if self.rename.is_some() => Some(CancelRename),
            "escape" if self.ui.dismiss() => None,
            "title" => {
                if let Some(d) = self.draft.as_mut() {
                    d.title = value;
                }
                None
            }
            "start" if self.rename.is_none() && !self.ui.has_popup() => {
                self.draft.as_ref().map(|d| Start(d.agent_id.clone()))
            }
            "next" | "back" => {
                self.cycle(key == "back");
                None
            }
            "directory" => {
                let (Some(draft), Some(field)) = (&mut self.draft, &self.draft_field) else {
                    return;
                };
                if value.is_empty() || value == draft.working_directory {
                    return;
                }
                draft.working_directory = value;
                // boffin: Blur first so GPUI doesn't refocus the field while AppKit replaces its placeholder.
                w.blur(cx);
                field.placeholder(placeholder(&draft.working_directory));
                w.focus(&field.native.focus_handle(cx), cx);
                None
            }
            "delete-confirmed" | "archive-confirmed" => {
                let changed = if key == "archive-confirmed" {
                    self.archive(&value)
                } else {
                    self.stop(&value);
                    self.model.delete(&value)
                };
                if changed {
                    self.save();
                    self.reconcile(w, cx);
                }
                None
            }
            _ => None,
        };
        if let Some(a) = action {
            self.action(a, w, cx);
        } else {
            self.changed(cx);
        }
    }
}
