use super::*;
use terminal::Event;
mod cards;
pub(crate) use cards::Card;

// Ghostty can deliver Claude's idle prompt as a desktop notification or a bare bell.
fn claude_reminder(message: Option<&str>) -> bool {
    message.is_none_or(|text| {
        text.trim()
            .trim_end_matches('.')
            .ends_with("Claude is waiting for your input")
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Running(Instant),
    Waiting(Instant),
    Settling { started: Instant, ended: Instant },
}

impl Turn {
    fn start(self) -> Instant {
        match self {
            Self::Running(t) | Self::Waiting(t) | Self::Settling { started: t, .. } => t,
        }
    }
    fn progress(previous: Option<Self>, active: bool, now: Instant) -> Option<Self> {
        match (previous, active) {
            (Some(Self::Waiting(t)), true) => Some(Self::Waiting(t)),
            (last, true) => Some(Self::Running(last.map_or(now, Self::start))),
            (Some(turn @ Self::Settling { .. }), false) => Some(turn),
            (Some(turn), false) => Some(Self::Settling {
                started: turn.start(),
                ended: now,
            }),
            (None, false) => None,
        }
    }
}

#[derive(Default)]
pub(crate) struct Activity {
    pub cards: HashMap<String, Card>,
    watchers: HashMap<String, gpui::Task<()>>,
    turns: HashMap<String, Turn>,
    finished: HashSet<String>,
    notifications: HashMap<String, uuid::Uuid>,
}

impl Activity {
    pub fn forget(&mut self, id: &str) {
        self.watchers.remove(id);
        self.cards.remove(id);
        self.turns.remove(id);
        self.finished.remove(id);
        self.notifications.remove(id);
    }
}

impl Simul {
    pub(crate) fn drain_events(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let pending: Vec<_> = self
            .terminals
            .iter()
            .filter_map(|(id, t)| {
                let events = t.events();
                (!events.is_empty()).then(|| (id.clone(), events))
            })
            .collect();
        let mut changed = false;
        for (id, events) in pending {
            let Some(session) = self.model.get(&id) else {
                continue;
            };
            let codex = session.agent_id == "codex";
            let claude = session.agent_id == "claude";
            let agent = session.agent_id != "shell";
            if claude
                && !self.activity.watchers.contains_key(&id)
                && let Some(thread) = session.agent_session_id.clone()
                && events
                    .iter()
                    .any(|e| matches!(e, Event::Submit | Event::Progress(true, _)))
            {
                self.follow(&id, &thread, cx);
            }
            changed |= self.starting.remove(&id);
            for event in events {
                match event {
                    Event::Exited => {
                        if self.archive(&id) {
                            self.save();
                            self.reconcile(w, cx);
                            changed = true;
                        }
                        break;
                    }
                    Event::Input | Event::Submit | Event::ApprovalShortcut => {
                        let answered = event == Event::Submit
                            || (event == Event::ApprovalShortcut
                                && self.activity.cards.get(&id).is_some_and(Card::approval));
                        if answered {
                            changed |= self.activity.cards.get_mut(&id).is_some_and(Card::clear);
                        } else if self.activity.cards.get(&id).is_some_and(Card::waiting) {
                            continue;
                        }
                        if let Some(turn @ Turn::Waiting(_)) = self.activity.turns.get_mut(&id) {
                            let start = turn.start();
                            *turn = Turn::Running(start);
                            self.working.insert(id.clone(), start);
                            changed = true;
                        } else if claude && !answered {
                            // Typing a draft or navigating doesn't start a new turn.
                            continue;
                        }
                        self.activity.finished.remove(&id);
                    }
                    Event::Attention(message) => {
                        let finished = claude && claude_reminder(message.as_deref());
                        if agent && let Some(message) = message.as_deref() {
                            let screen = if message.starts_with("Approval requested:") {
                                self.terminals[&id].screen()
                            } else {
                                String::new()
                            };
                            changed |= self
                                .activity
                                .cards
                                .entry(id.clone())
                                .or_default()
                                .notified(message, &screen);
                        }
                        if let Some(turn @ Turn::Running(_)) = self.activity.turns.get_mut(&id) {
                            *turn = Turn::Waiting(turn.start());
                            self.working.remove(&id);
                            changed = true;
                        }
                        changed |= self.flag_attention(&id, message, finished, cx);
                        if codex || claude {
                            self.refresh_usage(cx);
                        }
                    }
                    Event::Title(title) if codex => {
                        let (state, thread) = title.split_once(" | ").unwrap_or((&title, ""));
                        let thread = thread.trim_end_matches("...");
                        if state == "Working" && !thread.is_empty() {
                            self.follow(&id, thread, cx);
                        }
                        changed |= self.progress(&id, state != "Ready", cx)
                    }
                    Event::Progress(active, _) => changed |= self.progress(&id, active, cx),
                    _ => {}
                }
            }
        }
        if changed {
            self.changed(cx);
        }
    }

    fn progress(&mut self, id: &str, active: bool, cx: &mut Context<Self>) -> bool {
        let old = self.activity.turns.get(id).copied();
        let Some(next) = Turn::progress(old, active, Instant::now()) else {
            return false;
        };
        if Some(next) == old {
            return false;
        }
        self.activity.turns.insert(id.into(), next);
        match next {
            Turn::Running(start) => {
                if old.is_none()
                    && let Some(card) = self.activity.cards.get_mut(id)
                {
                    card.clear();
                }
                self.working.insert(id.into(), start);
                if self.activity.finished.remove(id) {
                    self.clear_attention(id);
                }
            }
            Turn::Settling { .. } => {
                if let Some(card) = self.activity.cards.get_mut(id)
                    && card.approval()
                {
                    card.clear();
                }
                self.working.remove(id);
                let id = id.to_owned();
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(2500))
                        .await;
                    let _ = this.update(cx, |s, cx| {
                        // Brief gaps between steps of one turn do not finish it.
                        if s.activity.turns.get(&id) != Some(&next) {
                            return;
                        }
                        s.activity.turns.remove(&id);
                        if s.model
                            .get(&id)
                            .is_some_and(|session| session.agent_id == "codex")
                        {
                            s.discover_thread(&id, cx);
                        } else if s.flag_attention(&id, None, true, cx) {
                            s.changed(cx);
                        }
                    });
                })
                .detach();
            }
            Turn::Waiting(_) => {}
        }
        true
    }

    pub(crate) fn clear_attention(&mut self, id: &str) {
        self.activity.notifications.remove(id);
        if self.attention.remove(id) {
            mac::notify(id, "", None);
        }
    }

    fn flag_attention(
        &mut self,
        id: &str,
        message: Option<String>,
        finished: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(s) = self.model.get(id) else {
            return false;
        };
        // The transcript, completion timer and idle prompt can arrive in any
        // order. Reading the first alert clears only the badge.
        if finished && !self.activity.finished.insert(id.into()) {
            return false;
        }
        if self.attention.contains(id) || (self.visible.as_deref() == Some(id) && mac::active()) {
            return false;
        }
        self.attention.insert(id.into());
        if self.isolated || !self.prefs.notifications {
            return true;
        }
        let transcript = if s.agent_id == "claude" {
            s.agent_session_id.clone()
        } else {
            None
        };
        let id = id.to_owned();
        let token = uuid::Uuid::new_v4();
        self.activity.notifications.insert(id.clone(), token);
        let text = cx.background_executor().spawn(async move {
            message
                .filter(|s| !s.trim().is_empty())
                .or_else(|| transcript.and_then(|id| launch::claude_last_reply(&id)))
                .unwrap_or_else(|| {
                    if finished {
                        "Finished, waiting for you".into()
                    } else {
                        "Needs your attention".into()
                    }
                })
        });
        cx.spawn(async move |this, cx| {
            let text = text.await;
            let _ = this.update(cx, |s, _| {
                if s.activity.notifications.get(&id) != Some(&token) {
                    return;
                }
                s.activity.notifications.remove(&id);
                if s.prefs.notifications
                    && s.attention.contains(&id)
                    && let Some(session) = s.model.get(&id)
                {
                    mac::notify(&id, &session.title, Some(&text));
                }
            });
        })
        .detach();
        true
    }

    fn ambiguous(&self, id: &str, cwd: &str) -> bool {
        self.model.sessions.iter().any(|other| {
            other.agent_id == "codex"
                && other.id != id
                && other.agent_session_id.is_none()
                && other.working_directory == cwd
                && (self.terminals.contains_key(&other.id)
                    || self.launching.contains_key(&other.id))
        })
    }

    fn discover_thread(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(session) = self.model.get(id) else {
            return;
        };
        let Some(since) = session.last_launched_at else {
            return;
        };
        let cwd = session.working_directory.clone();
        if launch::test_mode() || session.agent_session_id.is_some() || self.ambiguous(id, &cwd) {
            return;
        }
        let claimed = self
            .model
            .sessions
            .iter()
            .filter_map(|s| s.agent_session_id.clone())
            .collect();
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            let path = cwd.clone();
            let found = cx
                .background_executor()
                .spawn(async move { launch::codex_thread_id(&path, since, &claimed) })
                .await;
            let Some(found) = found else {
                return;
            };
            let _ = this.update(cx, |s, cx| {
                if s.ambiguous(&id, &cwd)
                    || s.model
                        .sessions
                        .iter()
                        .any(|t| t.agent_session_id.as_ref() == Some(&found))
                {
                    return;
                }
                if let Some(t) = s.model.get_mut(&id)
                    && t.last_launched_at == Some(since)
                    && t.agent_session_id.is_none()
                {
                    t.agent_session_id = Some(found);
                    s.save();
                    s.changed(cx);
                }
            });
        })
        .detach();
    }

    fn set_usage(&mut self, usage: usage::AgentUsage, cx: &mut Context<Self>) {
        if let Some(current) = self.usage.iter_mut().find(|u| u.agent_id == usage.agent_id) {
            if current == &usage {
                return;
            }
            *current = usage;
        } else {
            self.usage.push(usage);
            self.usage.sort_by(|a, b| a.agent_id.cmp(&b.agent_id));
        }
        cx.notify();
    }

    pub(crate) fn refresh_usage(&mut self, cx: &mut Context<Self>) {
        if launch::test_mode()
            || !self.prefs.show_limits
            || self
                .last_usage
                .is_some_and(|t| t.elapsed() < Duration::from_secs(120))
        {
            return;
        }
        let load_cache = self.last_usage.is_none();
        self.last_usage = Some(Instant::now());
        cx.spawn(async move |this, cx| {
            for agent in ["cache", "codex", "claude"] {
                if agent == "cache" && !load_cache {
                    continue;
                }
                let usage = cx
                    .background_executor()
                    .spawn(async move {
                        if agent == "cache" {
                            usage::cached_claude()
                        } else {
                            usage::refresh(agent)
                        }
                    })
                    .await;
                if let Some(fresh) = usage
                    && this.update(cx, |s, cx| s.set_usage(fresh, cx)).is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn start_timers(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut last_tick = Instant::now();
            let mut minute = last_tick;
            let mut refresh = last_tick;
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this
                    .update(cx, |s, cx| {
                        if refresh.elapsed() >= Duration::from_secs(300) {
                            if mac::active() {
                                s.refresh_usage(cx);
                            }
                            refresh = Instant::now();
                        }
                        let counts_changed = s.refresh_terminals();
                        let now = Instant::now();
                        let minute_elapsed = now.duration_since(minute) >= Duration::from_secs(60);
                        if minute_elapsed {
                            minute = now;
                        }
                        // Each turn crosses the minute boundary at a different time.
                        let turn_changed = |(id, start): (&String, &Instant)| {
                            now.duration_since(*start).as_secs() / 60
                                != last_tick.duration_since(*start).as_secs() / 60
                                && !s.activity.cards.get(id).is_some_and(Card::waiting)
                        };
                        if s.prefs.sidebar_visible
                            && (counts_changed
                                || s.working.iter().any(turn_changed)
                                || minute_elapsed
                                    && (!s.usage.is_empty()
                                        || s.model.sessions.iter().any(|x| !x.is_active())))
                        {
                            cx.notify();
                        }
                        last_tick = now;
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_reminders_are_distinct_from_permission_requests() {
        assert!(claude_reminder(None));
        assert!(claude_reminder(Some("Claude is waiting for your input")));
        assert!(claude_reminder(Some(
            "Claude Code: Claude is waiting for your input.\n"
        )));
        assert!(!claude_reminder(Some(
            "Claude needs your permission to use Bash"
        )));
    }

    #[test]
    fn short_gaps_keep_the_same_turn_and_new_reports_do_not_extend_the_delay() {
        let start = Instant::now();
        let end = start + Duration::from_secs(5);
        let settle = Turn::progress(Some(Turn::Running(start)), false, end);
        assert_eq!(
            Turn::progress(settle, false, end + Duration::from_secs(1)),
            settle
        );
        assert_eq!(
            Turn::progress(settle, true, end),
            Some(Turn::Running(start))
        );
        assert_eq!(Turn::progress(None, false, end), None);
    }
    #[test]
    fn waiting_survives_more_progress() {
        let t = Instant::now();
        assert_eq!(
            Turn::progress(Some(Turn::Waiting(t)), true, t),
            Some(Turn::Waiting(t))
        );
    }
}
