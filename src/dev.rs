//! Test-copy driver. Only available with an isolated data directory and both test flags.
use super::*;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;

pub fn log(line: &str) {
    if let Ok(mut file) = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(store::data_dir().join("devlog"))
    {
        let _ = writeln!(file, "{line}");
    }
}

impl Simul {
    pub fn dev_commands(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.dev || !self.isolated || !launch::test_mode() {
            return;
        }
        let Ok(file) = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(store::data_dir().join("devcmd"))
        else {
            return;
        };
        let mut commands = String::new();
        if !file.metadata().is_ok_and(|m| m.is_file())
            || file.take(65536).read_to_string(&mut commands).is_err()
        {
            return;
        }
        cx.spawn_in(w, async move |this, cx| {
            for line in commands.lines() {
                let (op, rest) = line.split_once(' ').unwrap_or((line, ""));
                if op == "wait" {
                    if let Ok(delay) = rest.parse::<f64>()
                        && (0.0..=30.0).contains(&delay)
                    {
                        cx.background_executor()
                            .timer(Duration::from_secs_f64(delay))
                            .await;
                    }
                    continue;
                }
                #[cfg(simul_render_test)]
                if op == "capture" {
                    let _ = cx.update(|w, cx| {
                        w.refresh();
                        w.draw(cx).clear(cx);
                        match w.render_to_image() {
                            Ok(image) => {
                                if let Err(error) =
                                    image.save(store::data_dir().join("capture.png"))
                                {
                                    log(&format!("capture error {error}"));
                                }
                            }
                            Err(error) => log(&format!("capture error {error}")),
                        }
                    });
                    continue;
                }
                if this
                    .update_in(cx, |s, w, cx| s.dev_command(op, rest, w, cx))
                    .is_err()
                {
                    return;
                }
            }
            log("done");
        })
        .detach();
    }

    fn dev_command(&mut self, op: &str, rest: &str, w: &mut Window, cx: &mut Context<Self>) {
        let find = |name: &str| {
            self.model
                .sessions
                .iter()
                .rev()
                .find(|s| s.title == name || s.id == name)
                .map(|s| s.id.clone())
        };
        let target = if rest.is_empty() {
            self.model.selected.clone()
        } else {
            find(rest)
        };
        match op {
            "session" => {
                let Some((agent, path)) = rest.split_once(' ') else {
                    return;
                };
                if !model::AGENTS.iter().any(|(id, _)| *id == agent) {
                    return;
                }
                let session = Session::new("", path, agent, false);
                let id = session.id.clone();
                self.model.insert(session, None);
                self.action(Action::Select(id.clone()), w, cx);
                log(&format!("session: {id}"));
            }
            "select" => {
                if let Some(id) = target {
                    self.action(Action::Select(id), w, cx);
                }
            }
            "screen" => log(&target
                .and_then(|id| self.terminals.get(&id))
                .map(Terminal::screen)
                .unwrap_or_else(|| "screen: no terminal".into())),
            "type" => {
                if let Some(t) = self.current_term() {
                    t.paste(rest);
                }
            }
            "press" if rest == "return" => {
                if let Some(t) = self.current_term() {
                    t.press_return();
                }
            }
            "key" => {
                let mut words = rest.splitn(3, ' ');
                if let (Some(Ok(code)), Some(Ok(mods))) =
                    (words.next().map(str::parse), words.next().map(str::parse))
                {
                    let s = words.next().unwrap_or_default();
                    mac::test_key(code, mods, if s == "return" { "\r" } else { s });
                }
            }
            "copy" => {
                if let Some(t) = self.current_term() {
                    t.copy();
                }
            }
            "paste" => {
                if let Some(t) = self.current_term() {
                    t.paste_clipboard();
                }
            }
            "select-all" => {
                if let Some(t) = self.current_term() {
                    t.select_all();
                }
            }
            "resize" => w.resize(size(px(1080.), px(670.))),
            "status" => log(&serde_json::json!({
                "size":[f32::from(w.viewport_size().width),f32::from(w.viewport_size().height)],
                "frames": self.terminals.iter().filter(|(_,term)|term.has_frame()).map(|(id,_)|id).collect::<Vec<_>>(),
                "selected":self.selected().map(|s|&s.title),
                "draft":self.draft.as_ref().map(|s|&s.agent_id),
                "renaming":self.rename.is_some(),
                "sidebar":self.prefs.sidebar_visible,
                "sessions":self.model.sessions,
                "errors":self.errors, "storage":self.storage_error,
                "cards":self.activity.cards,
                "working":self.working.keys().collect::<Vec<_>>(),
                "waiting":self.attention, "visible":self.visible,
                "live":self.terminals.iter().filter(|(_,term)|!term.exited())
                    .map(|(id,term)|(id,term.pid())).collect::<HashMap<_,_>>()
            })
            .to_string()),
            "quit" => {
                self.launching.clear();
                self.terminals.clear();
                self.visible = None;
                self.update_modes();
                mac::quit();
            }
            "new" | "new-folder" | "start" | "next" | "back" | "close" | "archive" | "sleep"
            | "previous" | "rename" | "escape" | "sidebar" | "settings" | "slot" | "directory" => {
                self.command(op, rest.into(), w, cx)
            }
            _ => log(&format!("Unknown command: {op}")),
        }
    }

    fn current_term(&self) -> Option<&Terminal> {
        self.visible.as_ref().and_then(|id| self.terminals.get(id))
    }
}
