use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use uuid::Uuid;

mod date;
#[cfg(test)]
mod tests;

pub const AGENTS: [(&str, &str); 4] = [
    ("claude", "Claude"),
    ("codex", "Codex"),
    ("opencode", "OpenCode / Z.ai"),
    ("shell", "Shell"),
];

pub fn agent_name(id: &str) -> &str {
    AGENTS
        .iter()
        .find(|(key, _)| *key == id)
        .map_or(id, |(_, name)| name)
}

pub fn now() -> f64 {
    jiff::Timestamp::now().as_nanosecond() as f64 / 1e9
}

fn new_id() -> String {
    Uuid::new_v4().to_string().to_ascii_uppercase()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TitleOrigin {
    #[default]
    Provided,
    Placeholder,
    Prompt,
    Provider,
}

// Swift's decodeIfPresent accepts both omitted keys and explicit nulls.
fn default_if_null<'de, T, D>(reader: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(reader)?.unwrap_or_default())
}

/// Only these fields go into sessions.json. Process state belongs to the window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub title: String,
    #[serde(default, deserialize_with = "default_if_null")]
    pub title_origin: TitleOrigin,
    pub working_directory: String,
    #[serde(rename = "agentID")]
    pub agent_id: String,
    pub is_archived: bool,
    pub sort_order: i64,
    #[serde(with = "date")]
    pub created_at: f64,
    #[serde(with = "date")]
    pub last_opened_at: f64,
    #[serde(default, deserialize_with = "default_if_null")]
    pub skip_permissions: bool,
    #[serde(rename = "agentSessionID", skip_serializing_if = "Option::is_none")]
    pub agent_session_id: Option<String>,
    #[serde(
        default,
        with = "date::optional",
        skip_serializing_if = "Option::is_none"
    )]
    pub last_launched_at: Option<f64>,
    #[serde(
        default,
        with = "date::optional",
        skip_serializing_if = "Option::is_none"
    )]
    pub archived_at: Option<f64>,
    #[serde(
        default,
        with = "date::optional",
        skip_serializing_if = "Option::is_none"
    )]
    pub slept_at: Option<f64>,
    #[serde(rename = "folderID", skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_title: Option<String>,
}

impl Session {
    pub fn new(
        title: &str,
        working_directory: &str,
        agent_id: &str,
        skip_permissions: bool,
    ) -> Self {
        let created_at = now();
        let (title, title_origin) = if title.trim().is_empty() {
            let name = Path::new(working_directory)
                .file_name()
                .and_then(|f| f.to_str());
            (
                name.unwrap_or_else(|| agent_name(agent_id)),
                TitleOrigin::Placeholder,
            )
        } else {
            (title.trim(), TitleOrigin::Provided)
        };
        Self {
            id: new_id(),
            title: title.into(),
            title_origin,
            working_directory: working_directory.into(),
            agent_id: agent_id.into(),
            is_archived: false,
            sort_order: 0,
            created_at,
            last_opened_at: created_at,
            skip_permissions: skip_permissions
                && matches!(agent_id, "claude" | "codex" | "opencode"),
            agent_session_id: None,
            last_launched_at: None,
            archived_at: None,
            slept_at: None,
            folder_id: None,
            folder_title: None,
        }
    }

    pub fn is_active(&self) -> bool {
        !self.is_archived && self.slept_at.is_none()
    }

    pub fn record_launch(&mut self) {
        if self.agent_id == "claude" && self.agent_session_id.is_none() {
            self.agent_session_id = Some(self.id.to_ascii_lowercase());
        }
        self.last_launched_at = Some(now());
    }

    pub fn archived_date(&self) -> f64 {
        self.archived_at.unwrap_or(self.last_opened_at)
    }

    fn rename(&mut self, title: &str) -> bool {
        let title = title.trim();
        if title.is_empty() || (self.title == title && self.title_origin == TitleOrigin::Provided) {
            return false;
        }
        self.title = title.into();
        self.title_origin = TitleOrigin::Provided;
        true
    }
}

#[derive(Default)]
pub struct Model {
    pub sessions: Vec<Session>,
    pub selected: Option<String>,
    pub collapsed: HashSet<String>,
    previous: Option<String>,
}

impl Model {
    pub fn new(mut sessions: Vec<Session>) -> Self {
        let mut order: Vec<_> = sessions.iter_mut().collect();
        order.sort_by_key(|s| (s.is_archived, s.sort_order));
        let selected = order.iter().find(|s| s.is_active()).map(|s| s.id.clone());
        for (index, session) in order.into_iter().enumerate() {
            session.sort_order = index as i64;
        }
        Self {
            sessions,
            selected,
            ..Self::default()
        }
    }

    pub fn get(&self, id: &str) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    fn active_indices(&self) -> Vec<usize> {
        let mut active: Vec<_> = self
            .sessions
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.is_active().then_some(i))
            .collect();
        active.sort_by_key(|&i| self.sessions[i].sort_order);
        active
    }

    pub fn active(&self) -> Vec<&Session> {
        self.active_indices()
            .into_iter()
            .map(|i| &self.sessions[i])
            .collect()
    }

    pub fn sleeping(&self) -> Vec<&Session> {
        let mut sleeping: Vec<_> = self
            .sessions
            .iter()
            .filter(|s| !s.is_archived && s.slept_at.is_some())
            .collect();
        sleeping.sort_by(|a, b| {
            b.slept_at
                .unwrap_or_default()
                .total_cmp(&a.slept_at.unwrap_or_default())
        });
        sleeping
    }

    pub fn archived(&self) -> Vec<&Session> {
        let mut archived: Vec<_> = self.sessions.iter().filter(|s| s.is_archived).collect();
        archived.sort_by(|a, b| b.archived_date().total_cmp(&a.archived_date()));
        archived
    }

    pub fn shown_folders(&self) -> HashSet<String> {
        let mut seen = HashSet::new();
        self.sessions
            .iter()
            .filter(|s| s.is_active())
            .filter_map(|s| s.folder_id.as_ref())
            .filter(|f| !seen.insert(f.as_str()))
            .cloned()
            .collect()
    }

    fn custom_folder_title(&self, folder: &str) -> Option<&str> {
        self.sessions
            .iter()
            .filter(|s| s.folder_id.as_deref() == Some(folder))
            .find_map(|s| s.folder_title.as_deref())
    }

    pub fn folder_title(&self, folder: &str) -> &str {
        if let Some(title) = self.custom_folder_title(folder) {
            return title;
        }
        self.sessions
            .iter()
            .filter(|s| s.folder_id.as_deref() == Some(folder) && s.is_active())
            .min_by_key(|s| s.sort_order)
            .map_or("", |s| s.title.as_str())
    }

    /// The first awake member takes the folder's place in the sidebar.
    fn groups(&self) -> Vec<Vec<usize>> {
        let mut positions = HashMap::new();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for index in self.active_indices() {
            let position = match self.sessions[index].folder_id.as_deref() {
                Some(folder) => *positions.entry(folder).or_insert(groups.len()),
                None => groups.len(),
            };
            if position == groups.len() {
                groups.push(Vec::new());
            }
            groups[position].push(index);
        }
        groups
    }

    pub fn sidebar_order(&self) -> Vec<&Session> {
        self.groups()
            .into_iter()
            .flatten()
            .map(|i| &self.sessions[i])
            .collect()
    }

    pub fn slots(&self) -> Vec<&Session> {
        self.groups()
            .into_iter()
            .filter(|group| {
                group.len() == 1
                    || self.sessions[group[0]]
                        .folder_id
                        .as_ref()
                        .is_none_or(|f| !self.collapsed.contains(f))
            })
            .flatten()
            .map(|i| &self.sessions[i])
            .collect()
    }

    pub fn previous(&self) -> Option<&str> {
        self.previous
            .as_deref()
            .filter(|id| self.get(id).is_some_and(Session::is_active))
    }

    fn choose(&mut self, next: Option<String>) {
        if self.selected == next {
            return;
        }
        if let Some(old) = self
            .selected
            .take()
            .filter(|id| self.get(id).is_some_and(Session::is_active))
        {
            self.previous = Some(old);
        }
        self.selected = next;
    }

    /// True only when the change needs to be saved. Switching alone is ephemeral.
    pub fn select(&mut self, id: &str) -> bool {
        let Some(session) = self.get_mut(id) else {
            return false;
        };
        let mut save = session.slept_at.take().is_some();
        let time = now();
        if time - session.last_opened_at > 300.0 {
            session.last_opened_at = time;
            save = true;
        }
        self.choose(Some(id.into()));
        save
    }

    pub fn insert(&mut self, mut session: Session, parent: Option<&str>) -> bool {
        if self.get(&session.id).is_some() {
            return false;
        }
        if let Some(parent) = parent
            .and_then(|id| self.get_mut(id))
            .filter(|s| s.is_active())
        {
            let folder = parent.folder_id.get_or_insert_with(new_id).clone();
            session.folder_title = self.custom_folder_title(&folder).map(String::from);
            self.collapsed.remove(&folder);
            session.folder_id = Some(folder);
        }
        session.sort_order = self
            .sessions
            .iter()
            .map(|s| s.sort_order)
            .max()
            .map_or(0, |n| n.saturating_add(1));
        self.choose(Some(session.id.clone()));
        self.sessions.push(session);
        true
    }

    fn select_after_removal(&mut self, id: &str) {
        if self.selected.as_deref() == Some(id) {
            let next = self.active().first().map(|s| s.id.clone());
            self.choose(next);
        }
    }

    pub fn archive(&mut self, id: &str, archived: bool) -> bool {
        let Some(session) = self.get_mut(id) else {
            return false;
        };
        if session.is_archived == archived {
            return false;
        }
        session.is_archived = archived;
        session.archived_at = archived.then(now);
        if archived {
            session.slept_at = None;
            self.select_after_removal(id);
        }
        true
    }

    pub fn sleep(&mut self, id: &str) -> bool {
        let Some(session) = self.get_mut(id).filter(|s| s.is_active()) else {
            return false;
        };
        session.slept_at = Some(now());
        self.select_after_removal(id);
        true
    }

    pub fn delete(&mut self, id: &str) -> bool {
        let Some(index) = self.sessions.iter().position(|s| s.id == id) else {
            return false;
        };
        self.sessions.remove(index);
        self.select_after_removal(id);
        true
    }

    pub fn rename(&mut self, id: &str, title: &str) -> bool {
        self.get_mut(id).is_some_and(|s| s.rename(title))
    }

    pub fn rename_folder(&mut self, folder: &str, title: &str) -> bool {
        let title = title.trim();
        let name = (!title.is_empty()).then_some(title);
        let mut changed = false;
        for session in &mut self.sessions {
            if session.folder_id.as_deref() == Some(folder)
                && session.folder_title.as_deref() != name
            {
                session.folder_title = name.map(String::from);
                changed = true;
            }
        }
        changed
    }

    fn save_groups(&mut self, groups: Vec<Vec<usize>>) {
        // Keep sleeping and archived sessions' places in the order.
        let slots: Vec<_> = self.active().iter().map(|s| s.sort_order).collect();
        for (i, slot) in groups.into_iter().flatten().zip(slots) {
            self.sessions[i].sort_order = slot;
        }
    }

    /// A top-level drag moves an entire folder, even when it is collapsed.
    pub fn reorder(&mut self, source: &str, destination: &str) -> bool {
        let mut groups = self.groups();
        let find = |id: &str| {
            groups
                .iter()
                .position(|g| g.iter().any(|&i| self.sessions[i].id == id))
        };
        let (Some(from), Some(to)) = (find(source), find(destination)) else {
            return false;
        };
        if from == to {
            return false;
        }
        let moved = groups.remove(from);
        groups.insert(to, moved);
        self.save_groups(groups);
        true
    }

    pub fn move_in_folder(&mut self, source: &str, destination: &str) -> bool {
        let Some(folder) = self.get(source).and_then(|s| s.folder_id.as_ref()) else {
            return false;
        };
        let mut members: Vec<_> = self
            .active_indices()
            .into_iter()
            .filter(|&i| self.sessions[i].folder_id.as_ref() == Some(folder))
            .collect();
        let find = |id: &str| members.iter().position(|&i| self.sessions[i].id == id);
        let (Some(from), Some(to)) = (find(source), find(destination)) else {
            return false;
        };
        if from == to {
            return false;
        }
        let slots: Vec<_> = members
            .iter()
            .map(|&i| self.sessions[i].sort_order)
            .collect();
        let moved = members.remove(from);
        members.insert(to, moved);
        for (i, slot) in members.into_iter().zip(slots) {
            self.sessions[i].sort_order = slot;
        }
        true
    }

    pub fn join(&mut self, id: &str, target: &str) -> bool {
        if id == target || !self.get(id).is_some_and(Session::is_active) {
            return false;
        }
        let Some(destination) = self.get_mut(target).filter(|s| s.is_active()) else {
            return false;
        };
        let folder = destination.folder_id.get_or_insert_with(new_id).clone();
        let name = self.custom_folder_title(&folder).map(String::from);
        let Some(index) = self.sessions.iter().position(|s| s.id == id) else {
            return false;
        };
        if self.sessions[index].folder_id.as_ref() == Some(&folder) {
            return false;
        }
        let mut groups = self.groups();
        for group in &mut groups {
            group.retain(|&i| i != index);
            if group.iter().any(|&i| self.sessions[i].id == target) {
                group.push(index);
            }
        }
        self.sessions[index].folder_id = Some(folder);
        self.sessions[index].folder_title = name;
        self.save_groups(groups);
        true
    }

    pub fn leave_folder(&mut self, id: &str, above: bool) -> bool {
        let Some(session) = self.get(id).filter(|s| s.is_active()) else {
            return false;
        };
        if session.folder_id.is_none() {
            return false;
        }
        let mut groups = self.groups();
        for group in &mut groups {
            if let Some(from) = group.iter().position(|&i| self.sessions[i].id == id) {
                let i = group.remove(from);
                self.sessions[i].folder_id = None;
                self.sessions[i].folder_title = None;
                if above {
                    group.insert(0, i);
                } else {
                    group.push(i);
                }
                self.save_groups(groups);
                return true;
            }
        }
        false
    }
}
