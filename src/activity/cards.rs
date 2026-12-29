use super::*;
use launch::feed::{Feed, Notice, Report};

#[derive(Default, serde::Serialize)]
pub(crate) struct Card {
    pub report: Report,
    alert: Option<Notice>,
    terminals: usize,
}

impl Card {
    pub fn notice(&self) -> Option<&Notice> {
        self.alert.as_ref().or(self.report.notice.as_ref())
    }

    pub fn waiting(&self) -> bool {
        self.notice().is_some_and(Notice::waiting)
    }

    pub(super) fn approval(&self) -> bool {
        matches!(self.notice(), Some(Notice::Approval(_)))
    }

    pub fn shells(&self) -> usize {
        self.terminals.max(self.report.shells.len())
    }

    pub(super) fn clear(&mut self) -> bool {
        let changed = self.notice().is_some();
        self.alert = None;
        self.report.notice = None;
        changed
    }

    pub(super) fn notified(&mut self, message: &str, screen: &str) -> bool {
        let alert = if message.starts_with("Approval requested:") {
            let reason = screen
                .lines()
                .rev()
                .take(16)
                .find_map(|line| line.trim().strip_prefix("Reason: "))
                .filter(|s| s.ends_with('?'));
            Notice::Approval(
                reason
                    .unwrap_or("Approve command?")
                    .chars()
                    .take(240)
                    .collect(),
            )
        } else if let Some(tool) = message.strip_prefix("Claude needs your permission to use ") {
            let tool = tool.split_whitespace().next().unwrap_or("tool");
            Notice::Approval(format!("Allow {}?", tool.trim_end_matches('.')))
        } else if let Some(reply) = Notice::reply(message) {
            reply
        } else {
            return false;
        };
        if self.alert.as_ref() == Some(&alert) {
            return false;
        }
        self.alert = Some(alert);
        true
    }
}

// Codex owns the background PTYs. Its /ps footer disappears when the last
// one exits, even if the agent has already finished its turn.
fn terminals(screen: &str) -> usize {
    screen
        .lines()
        .rev()
        .take(10)
        .find_map(|line| {
            let (prefix, suffix) = line.split_once(" background terminal")?;
            if !suffix.trim_start_matches('s').starts_with(" running") || !suffix.contains("/ps") {
                return None;
            }
            prefix.split_whitespace().next_back()?.parse().ok()
        })
        .unwrap_or(0)
}

impl Simul {
    pub(crate) fn follow(&mut self, id: &str, thread: &str, cx: &mut Context<Self>) {
        if self.activity.watchers.contains_key(id) {
            return;
        }
        let Some(session) = self.model.get(id) else {
            return;
        };
        let Some(since) = session.last_launched_at else {
            return;
        };
        let codex = session.agent_id == "codex";
        let thread = thread.to_owned();
        let key = id.to_owned();
        // One reader per live terminal. Dropping its task on sleep or exit
        // also prevents late results from reaching the next launch.
        let task = cx.spawn(async move |this, cx| {
            let mut feed = Feed::new(codex, since);
            let mut attempts = 0;
            loop {
                let name = thread.clone();
                let (next, change) = cx
                    .background_executor()
                    .spawn(async move {
                        if !feed.connected() {
                            feed.connect(&name)
                        }
                        let change = feed.poll();
                        (feed, change)
                    })
                    .await;
                feed = next;
                if let Some(report) = change
                    && this
                        .update(cx, |s, cx| {
                            let card = s.activity.cards.entry(key.clone()).or_default();
                            if card.report != report {
                                let was_waiting = card.waiting();
                                card.report = report;
                                if !was_waiting && card.waiting() {
                                    let message = card.notice().map(|n| n.text().to_owned());
                                    let finished = !codex && !feed.has_tool_question();
                                    s.flag_attention(&key, message, finished, cx);
                                }
                                s.changed(cx);
                            }
                        })
                        .is_err()
                {
                    break;
                }
                if !feed.connected() {
                    attempts += 1;
                    if attempts >= 4 {
                        // A fresh CLI might not create its transcript until the first prompt.
                        let _ = this.update(cx, |s, _| {
                            s.activity.watchers.remove(&key);
                        });
                        break;
                    }
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        });
        self.activity.watchers.insert(id.into(), task);
    }

    pub(super) fn refresh_terminals(&mut self) -> bool {
        let mut changed = false;
        for (id, term) in &self.terminals {
            let current = self.activity.cards.get(id).map_or(0, |c| c.terminals);
            if (current == 0 && !self.activity.turns.contains_key(id))
                || !self.model.get(id).is_some_and(|s| s.agent_id == "codex")
            {
                continue;
            }
            let count = terminals(&term.screen());
            if current != count {
                self.activity.cards.entry(id.clone()).or_default().terminals = count;
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_running_terminal_footer_counts() {
        assert_eq!(
            terminals("· 1 background terminal running · /ps to view · /stop to close"),
            1
        );
        assert_eq!(
            terminals("2 background terminals running · /ps to view\n› "),
            2
        );
        assert_eq!(terminals("There are 3 background terminals running"), 0);
        assert_eq!(terminals("› "), 0);
    }

    #[test]
    fn approvals_show_the_question_without_the_command() {
        let mut card = Card::default();
        assert!(card.notified(
            "Approval requested: some command",
            "Reason: May I preview this?\n$ some command"
        ));
        assert_eq!(card.notice().unwrap().text(), "May I preview this?");
        assert!(card.clear());
        assert!(!card.notified("Claude is waiting for your input", ""));
        assert!(card.notified("Claude needs your permission to use Bash", ""));
        assert_eq!(card.notice().unwrap().text(), "Allow Bash?");
    }
}
