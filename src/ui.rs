mod card;
mod drag;
mod footer;
mod graphics;
mod limits;
mod menu;
mod setup;
mod sidebar;
mod status;

use crate::{Action, Simul};
use gpui::{
    AnyElement, AnyView, App, Context, FontWeight, Role, ScrollHandle, Window, WindowControlArea,
    div, prelude::*, px, rgb,
};

const SECONDARY: u32 = 0xaaaeb5;
const ORANGE: u32 = 0xff9f0a;
const RED: u32 = 0xff453a;
const WHITE: u32 = 0xffffff;

#[derive(Default)]
pub(crate) struct UiState {
    pub(crate) update_status: String,
    menu: Option<menu::Menu>,
    archive: bool,
    hovered_limit: Option<String>,
    cards: ScrollHandle,
    sleeping_rows: gpui::UniformListScrollHandle,
    archive_rows: gpui::UniformListScrollHandle,
    last_selected: Option<String>,
    drop_target: Option<drag::Target>,
}

impl UiState {
    pub(crate) fn has_popup(&self) -> bool {
        self.menu.is_some() || self.archive
    }

    pub(crate) fn close_all(&mut self) {
        self.menu = None;
        self.archive = false;
    }

    pub(crate) fn show_archive(&mut self) {
        self.menu = None;
        self.archive = true;
    }

    pub(crate) fn dismiss(&mut self) -> bool {
        if self.menu.take().is_some() {
            return true;
        }
        std::mem::take(&mut self.archive)
    }
}

struct Tooltip(String);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(450.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(rgb(0x28292d))
            .border_1()
            .border_color(rgb(WHITE).alpha(0.14))
            .shadow_md()
            .font_family(".SystemUIFont")
            .text_size(px(11.5))
            .line_height(px(15.))
            .text_color(rgb(0xf1f1f3))
            .child(self.0.clone())
    }
}

fn tip(text: impl Into<String>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| Tooltip(text.clone())).into()
}

fn abbreviate(path: &str, home: &str) -> String {
    match path.strip_prefix(home) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

impl Simul {
    pub(crate) fn toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let button = |symbol: &'static str, help: &str, action: Action| {
            let tint = if matches!(action, Action::Updates) {
                self.accent
            } else {
                SECONDARY
            };
            div()
                .id(symbol)
                .role(Role::Button)
                .aria_label(help.to_owned())
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.))
                .h(px(22.))
                .rounded(px(6.))
                .hover(|style| style.bg(rgb(WHITE).alpha(0.08)))
                .tooltip(tip(help))
                .child(self.symbol(symbol, 13., tint))
                .on_click(cx.listener(move |s, _, w, cx| s.action(action.clone(), w, cx)))
        };

        div()
            .id("titlebar")
            .role(Role::Toolbar)
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(32.))
            .gap(px(2.))
            .pr(px(8.))
            .child(
                div()
                    .w(px(if window.is_fullscreen() { 6. } else { 76. }))
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(button(
                "sidebar.left",
                "Toggle sidebar  ⌘B",
                Action::ToggleSidebar,
            ))
            .child(button("gearshape", "Settings  ⌘,", Action::Settings))
            .when(!self.prefs.sidebar_visible, |bar| {
                bar.when_some(self.available_update.as_ref(), |bar, version| {
                    bar.child(button(
                        "arrow.up.circle.fill",
                        &self.update_help(version),
                        Action::Updates,
                    ))
                })
            })
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .when(self.prefs.sidebar_visible, |bar| {
                bar.child(button("plus", "New session  ⌘N", Action::New(false)))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abbreviates_only_inside_home() {
        assert_eq!(abbreviate("/Users/me", "/Users/me"), "~");
        assert_eq!(abbreviate("/Users/me/project", "/Users/me"), "~/project");
        assert_eq!(abbreviate("/Users/mean", "/Users/me"), "/Users/mean");
    }
}
