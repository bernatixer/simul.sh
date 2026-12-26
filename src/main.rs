mod actions;
mod activity;
mod assets;
mod dev;
mod mac;
mod sessions;
mod terminal;
mod ui;
use actions::{Action, Draft, Rename};
use gpui::{
    AnyElement, Bounds, Context, Focusable, TitlebarOptions, Window, WindowBounds, WindowOptions,
    div, point, prelude::*, px, rgb, rgba, size,
};
use mac::{Field, Preferences};
use simul::{
    launch,
    model::{self, Model, Session},
    store, usage,
};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
use terminal::Terminal;

struct Simul {
    model: Model,
    store: store::Store,
    prefs: Preferences,
    home: String,
    background: u32,
    sidebar_color: u32,
    accent: u32,
    assets: assets::Assets,
    ui: ui::UiState,
    draft: Option<Draft>,
    draft_field: Option<Field>,
    rename: Option<Rename>,
    terminals: HashMap<String, Terminal>,
    visible: Option<String>,
    launching: HashMap<String, uuid::Uuid>,
    errors: HashMap<String, String>,
    starting: HashSet<String>,
    working: HashMap<String, Instant>,
    attention: HashSet<String>,
    activity: activity::Activity,
    usage: Vec<usage::AgentUsage>,
    last_usage: Option<Instant>,
    available_update: Option<String>,
    dirty: bool,
    storage_error: Option<String>,
    isolated: bool,
    dev: bool,
    menu_snapshot: String,
}

fn main() {
    let isolated = std::env::var_os("SIMUL_DATA_DIR").is_some();
    let dev = isolated
        && launch::test_mode()
        && std::env::var_os("SIMUL_DEV_HOOKS").is_some_and(|v| v == "1");
    // SAFETY: scrub before starting GPUI, Ghostty or any application worker.
    unsafe { launch::scrub_environment() };
    let events = mac::prepare(isolated);
    let platform = gpui_platform_macos::MacPlatform::new(false);
    gpui::Application::with_platform(std::rc::Rc::new(platform)).run(move |cx| {
        mac::dark();
        let startup = || -> Result<_, String> {
            let events = events?;
            if !isolated && mac::other_instance() {
                return Err(
                    "Simul is already open. For a test copy, set a separate SIMUL_DATA_DIR.".into(),
                );
            }
            let (store, sessions) = store::Store::open()?;
            let background = terminal::init()?;
            Ok((events, store, sessions, background))
        };
        let (events, store, sessions, background) = match startup() {
            Ok(data) => data,
            Err(error) => {
                eprintln!("{error}");
                if !isolated {
                    mac::error(&error);
                }
                cx.quit();
                return;
            }
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1440.), px(900.)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("Simul".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(12.), px(9.))),
            }),
            focus: !launch::test_mode(),
            ..Default::default()
        };
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let task = cx.open_window(options, move |window, cx| {
            let accent = mac::accent();
            let prefs = Preferences::load();
            let setup = mac::setup(window, dev, prefs.notifications);
            let mut app = Simul {
                model: Model::new(sessions),
                store,
                prefs,
                home: std::env::home_dir()
                    .unwrap_or_else(|| "/".into())
                    .to_string_lossy()
                    .into_owned(),
                background,
                sidebar_color: mac::sidebar(background),
                accent,
                assets: assets::Assets::new(accent),
                ui: Default::default(),
                draft: None,
                draft_field: None,
                rename: None,
                terminals: HashMap::new(),
                visible: None,
                launching: HashMap::new(),
                errors: HashMap::new(),
                starting: HashSet::new(),
                working: HashMap::new(),
                attention: HashSet::new(),
                activity: Default::default(),
                usage: vec![],
                last_usage: None,
                available_update: None,
                dirty: false,
                storage_error: None,
                isolated,
                menu_snapshot: String::new(),
                dev,
            };
            cx.new(|cx| {
                match setup {
                    Ok(()) => app.start(events, window, cx),
                    Err(error) => {
                        eprintln!("{error}");
                        cx.quit();
                    }
                }
                app
            })
        });
        cx.spawn(async move |cx| {
            if let Err(err) = task.await {
                eprintln!("Failed to open Simul: {err}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

impl Simul {
    fn start(
        &mut self,
        events: async_channel::Receiver<mac::Message>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.on_window_should_close(cx, |_, _| {
            mac::quit();
            false
        });
        cx.on_app_quit(|app, _| {
            app.launching.clear();
            app.terminals.clear();
            terminal::shutdown();
            if app.dirty {
                app.save();
            }
            async {}
        })
        .detach();
        cx.observe_window_activation(window, |s, w, cx| {
            if w.is_window_active() {
                if let Some(id) = s.visible.clone() {
                    s.clear_attention(&id);
                }
                s.refresh_usage(cx);
            } else {
                if s.rename.is_some() {
                    s.action(Action::FinishRename, w, cx);
                }
                s.ui.close_all();
            }
            s.changed(cx);
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(message) = events.recv().await {
                if this
                    .update_in(cx, |s, w, cx| match message {
                        mac::Message::Wake => {
                            mac::begin_drain();
                            s.drain_events(w, cx);
                        }
                        mac::Message::Command(command, value) => s.command(&command, value, w, cx),
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        self.start_timers(cx);
        self.refresh_usage(cx);
        self.reconcile(window, cx);
        self.changed(cx);
        if self.dev {
            dev::log("ready");
        }
    }

    fn is_draft(&self) -> bool {
        self.draft.is_some()
    }
    fn is_launching(&self, id: &str) -> bool {
        self.launching.contains_key(id) || self.starting.contains(id)
    }

    fn selected(&self) -> Option<&Session> {
        if self.is_draft() {
            return None;
        }
        self.model
            .selected
            .as_deref()
            .and_then(|id| self.model.get(id))
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let mut waiting = vec![];
        let mut working = vec![];
        for s in self.model.active() {
            if self.attention.contains(&s.id)
                || self
                    .activity
                    .cards
                    .get(&s.id)
                    .is_some_and(activity::Card::waiting)
            {
                waiting.push((&s.id, &s.title));
            } else if let Some(start) = self.working.get(&s.id) {
                working.push((
                    &s.id,
                    &s.title,
                    (model::now() - start.elapsed().as_secs_f64()).round() as i64,
                ));
            }
        }
        let slots: Vec<_> = self
            .model
            .slots()
            .into_iter()
            .take(9)
            .map(|s| (&s.id, &s.title))
            .collect();
        let state = serde_json::json!({
            "sidebar": self.prefs.sidebar_visible,
            "status": self.prefs.menu_bar,
            "slots": slots,
            "waiting": waiting,
            "working": working,
            "selected": self.selected().is_some(),
            "archived": self.selected().is_some_and(|s|s.is_archived)
        })
        .to_string();
        if self.menu_snapshot != state {
            mac::menu(&state);
            self.menu_snapshot = state;
        }
        self.update_modes();
        cx.notify();
        if self.dev {
            mac::test_frame();
        }
    }

    fn update_modes(&self) {
        mac::modes(
            self.is_draft(),
            self.rename.is_some(),
            self.ui.has_popup(),
            self.terminals.len() + self.launching.len(),
            self.dirty,
        );
    }

    fn placeholder(&self, cx: &mut Context<Self>) -> AnyElement {
        let session = self.selected();
        let mut view = div()
            .flex()
            .flex_col()
            .size_full()
            .gap(px(14.))
            .items_center()
            .justify_center()
            .text_color(rgb(0xb7bac2))
            .text_size(px(13.));
        let (title, details, button) = match session {
            None => {
                view = view.child(self.symbol("terminal", 40., 0xaaaeb5));
                (
                    "No Session Selected".into(),
                    "Create a session with ⌘N, or pick one from the sidebar.".into(),
                    "New Session",
                )
            }
            Some(s) if self.errors.contains_key(&s.id) => {
                view = view.child(self.symbol("exclamationmark.triangle", 28., 0xff9f0a));
                (
                    "Could not start session".into(),
                    self.errors[&s.id].clone(),
                    "Retry",
                )
            }
            Some(s) if s.is_archived => {
                view = view.child(self.symbol("archivebox", 32., 0xaaaeb5));
                (
                    "Archived Session".into(),
                    s.working_directory.clone(),
                    "Unarchive and Start",
                )
            }
            Some(s) => {
                view = view.child(self.icon(&s.agent_id, 32.));
                (
                    format!("Starting {}…", model::agent_name(&s.agent_id)),
                    s.working_directory.clone(),
                    "",
                )
            }
        };
        view.child(
            div()
                .text_size(px(16.))
                .text_color(rgb(0xebecef))
                .child(title),
        )
        .child(div().max_w(px(580.)).child(details))
        .when(!button.is_empty(), |el| {
            el.child(
                div()
                    .id("placeholder-action")
                    .bg(rgb(self.accent))
                    .text_color(rgb(0xffffff))
                    .rounded(px(7.))
                    .px(px(15.))
                    .py(px(6.))
                    .cursor_pointer()
                    .child(button)
                    .on_click(cx.listener(|s, _, w, cx| s.retry(w, cx))),
            )
        })
        .into_any_element()
    }
}

impl Render for Simul {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_modes();
        let detail = if self.is_draft() {
            self.new_session(window, cx)
        } else if let Some(id) = self.visible.as_ref()
            && let Some(t) = self.terminals.get(id)
        {
            div()
                .relative()
                .size_full()
                .child(t.native.clone())
                .when(self.starting.contains(id), |el| {
                    el.child(
                        div()
                            .absolute()
                            .inset_0()
                            .bg(rgb(self.background))
                            .child(self.placeholder(cx)),
                    )
                })
                .into_any_element()
        } else {
            self.placeholder(cx)
        };
        let mut body = div().flex().size_full().min_h_0().min_w_0();
        if self.prefs.sidebar_visible {
            body = body
                .child(
                    div()
                        .w(px(250.))
                        .h_full()
                        .flex_none()
                        .bg(rgb(self.sidebar_color))
                        .child(self.sidebar(window, cx)),
                )
                .child(div().flex_none().w(px(1.)).h_full().bg(rgba(0xffffff14)));
        }
        let mut column = div().flex().flex_col().flex_1().min_w_0().h_full();
        if !self.prefs.sidebar_visible {
            column = column.child(self.toolbar(window, cx));
        }
        body = body.child(column.child(div().flex_1().min_h_0().w_full().child(detail)));
        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(rgb(self.background))
            .text_color(rgb(0xeeeeef))
            .font_family(".SystemUIFont")
            .text_size(px(13.))
            .pt(px(mac::inset()))
            .child(body);
        if let Some(err) = &self.storage_error {
            root = root.child(
                div()
                    .id("storage-error")
                    .absolute()
                    .bottom(px(12.))
                    .right(px(12.))
                    .max_w(px(480.))
                    .rounded(px(8.))
                    .p(px(12.))
                    .bg(rgb(0x752d2e))
                    .occlude()
                    .cursor_pointer()
                    .child(format!("{err} Click to retry saving."))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.save();
                        s.changed(cx);
                    })),
            );
        }
        root.children(self.popup(window, cx))
    }
}
