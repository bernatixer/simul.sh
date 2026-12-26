use super::*;
use uuid::Uuid;

impl Simul {
    pub(crate) fn save(&mut self) {
        self.storage_error = self.store.save(&self.model.sessions).err();
        self.dirty = self.storage_error.is_some();
        if let Some(err) = &self.storage_error {
            eprintln!("Session save failed: {err}");
        }
    }

    pub(crate) fn retry(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.selected() else {
            self.action(Action::New(false), w, cx);
            return;
        };
        let id = s.id.clone();
        self.dirty |= self.model.archive(&id, false);
        self.errors.remove(&id);
        self.reconcile(w, cx);
        self.changed(cx);
    }

    pub(crate) fn reconcile(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let selected = self
            .selected()
            .filter(|s| s.is_active())
            .map(|s| s.id.clone());
        if self.visible != selected {
            if let Some(id) = self.visible.take()
                && let Some(old) = self.terminals.get(&id)
            {
                old.show(false);
            }
            if let Some(id) = selected.as_ref()
                && let Some(term) = self.terminals.get(id)
            {
                term.show(true);
                self.visible = Some(id.clone());
            }
        }
        if let Some(id) = selected.as_deref() {
            if mac::active() {
                self.clear_attention(id);
            }
            if !self.terminals.contains_key(id)
                && !self.launching.contains_key(id)
                && !self.errors.contains_key(id)
            {
                self.launch(id, w, cx);
            }
        }
        let view = self
            .rename
            .as_ref()
            .map(|r| &r.field.native)
            .or_else(|| self.draft_field.as_ref().map(|f| &f.native))
            .or_else(|| {
                self.visible
                    .as_ref()
                    .and_then(|id| self.terminals.get(id))
                    .map(|t| &t.native)
            });
        if let Some(view) = view {
            w.focus(&view.focus_handle(cx), cx);
        }
        w.refresh();
    }

    fn launch(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.model.get_mut(id) else {
            return;
        };
        session.record_launch();
        let session = session.clone();
        let extra = mac::extra(&session.agent_id);
        let id = id.to_owned();
        self.save();
        if self.storage_error.is_some() {
            self.errors
                .insert(id, "Save the session before starting it.".into());
            return;
        }
        let token = Uuid::new_v4();
        self.launching.insert(id.clone(), token);
        let task = cx
            .background_executor()
            .spawn(async move { launch::prepare(&session, &extra) });
        cx.spawn_in(w, async move |this, cx| {
            let spec = task.await;
            let _ = this.update_in(cx, |s, w, cx| {
                // boffin: an old launch must never replace a terminal after sleep and wake.
                if s.launching.get(&id) != Some(&token) {
                    return;
                }
                s.launching.remove(&id);
                let Some(session) = s.model.get(&id).filter(|s| s.is_active()) else {
                    return;
                };
                let is_agent = session.agent_id != "shell";
                match spec.and_then(|spec| Terminal::new(&spec, w, cx)) {
                    Err(error) => {
                        s.errors.insert(id.clone(), error);
                    }
                    Ok(terminal) => {
                        let current = s.selected().is_some_and(|session| session.id == id);
                        if !current {
                            terminal.show(false);
                        }
                        let thread = session.agent_session_id.clone();
                        s.terminals.insert(id.clone(), terminal);
                        if let Some(thread) = thread
                            && matches!(session.agent_id.as_str(), "claude" | "codex")
                        {
                            s.follow(&id, &thread, cx);
                        }
                        if is_agent {
                            s.cover_start(&id, cx);
                        }
                        if current {
                            s.reconcile(w, cx);
                        }
                        s.drain_events(w, cx);
                    }
                }
                s.changed(cx);
            });
        })
        .detach();
    }

    fn cover_start(&mut self, id: &str, cx: &mut Context<Self>) {
        let id = id.to_owned();
        let generation = self.model.get(&id).and_then(|s| s.last_launched_at);
        self.starting.insert(id.clone());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |s, cx| {
                if s.model.get(&id).and_then(|x| x.last_launched_at) == generation
                    && s.starting.remove(&id)
                {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn stop(&mut self, id: &str) {
        self.launching.remove(id);
        self.starting.remove(id);
        self.errors.remove(id);
        if self.visible.as_deref() == Some(id) {
            self.visible = None;
        }
        self.terminals.remove(id);
        self.working.remove(id);
        self.clear_attention(id);
        self.activity.forget(id);
        if self.rename.as_ref().is_some_and(|r| r.id == id) {
            self.rename = None;
        }
    }

    pub(crate) fn archive(&mut self, id: &str) -> bool {
        if !self.model.archive(id, true) {
            return false;
        }
        self.stop(id);
        true
    }
}
