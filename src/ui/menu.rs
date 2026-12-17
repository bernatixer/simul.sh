use super::*;
use gpui::{Div, MouseButton, MouseDownEvent, Pixels, Point, Stateful, anchored};

pub(super) struct Menu {
    position: Point<Pixels>,
    id: String,
    folder: bool,
}

pub(super) fn context(
    row: Stateful<Div>,
    id: &str,
    folder: bool,
    cx: &mut Context<Simul>,
) -> Stateful<Div> {
    let id = id.to_owned();
    row.on_mouse_down(
        MouseButton::Right,
        cx.listener(move |s, e: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            s.ui.menu = Some(Menu {
                id: id.clone(),
                folder,
                position: e.position,
            });
            cx.notify();
        }),
    )
}

impl Simul {
    pub(crate) fn popup(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.ui.has_popup() || !self.prefs.sidebar_visible {
            return None;
        }
        let mut layer = div().absolute().inset_0();
        if self.ui.archive {
            let sessions = self.model.archived();
            if sessions.is_empty() {
                self.ui.archive = false;
            } else {
                layer = layer
                    .child(backdrop(cx))
                    .child(self.archive_panel(&sessions, window, cx));
            }
        }
        if let Some(menu) = &self.ui.menu {
            if let Some(panel) = self.context_menu(menu, cx) {
                layer = layer.child(backdrop(cx)).child(panel);
            } else {
                self.ui.menu = None;
            }
        }
        Some(layer.into_any_element())
    }

    fn context_menu(&self, menu: &Menu, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = &menu.id;
        let item = |label: &'static str, icon: &'static str, action: Action| {
            let tint = match action {
                Action::Delete(_) => RED,
                Action::Archive(_) if label == "Archive" => ORANGE,
                _ => WHITE,
            };
            div()
                .id(label)
                .role(Role::MenuItem)
                .aria_label(label)
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(8.))
                .h(px(26.))
                .rounded(px(6.))
                .text_size(px(12.5))
                .text_color(rgb(if tint == WHITE { 0xe6e6e8 } else { tint }))
                .hover(move |style| {
                    style.bg(rgb(tint).alpha(if tint == WHITE { 0.1 } else { 0.15 }))
                })
                .child(div().w(px(16.)).flex().justify_center().child(self.symbol(
                    icon,
                    11.5,
                    if tint == WHITE { SECONDARY } else { tint },
                )))
                .child(label)
                .on_click(cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    s.ui.menu = None;
                    s.action(action.clone(), w, cx);
                }))
        };

        let mut panel = div()
            .id("context-menu")
            .role(Role::Menu)
            .occlude()
            .flex()
            .flex_col()
            .w(px(198.))
            .gap(px(1.))
            .p(px(5.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(WHITE).alpha(0.13))
            .bg(rgb(0x303236))
            .shadow_lg();
        if menu.folder {
            if !self.model.shown_folders().contains(id) {
                return None;
            }
            let (label, icon) = if self.model.collapsed.contains(id) {
                ("Expand", "chevron.down")
            } else {
                ("Collapse", "chevron.up")
            };
            panel = panel
                .child(item(
                    "Rename Folder",
                    "character.cursor.ibeam",
                    Action::RenameFolder(id.clone()),
                ))
                .child(item(label, icon, Action::Collapse(id.clone())));
        } else {
            let session = self.model.get(id)?;
            let state_action = if session.is_archived {
                item(
                    "Unarchive",
                    "tray.and.arrow.up",
                    Action::Archive(id.clone()),
                )
            } else if session.slept_at.is_some() {
                item("Wake", "sun.max", Action::Select(id.clone()))
            } else {
                item("Sleep", "moon.zzz", Action::Sleep(id.clone()))
            };
            panel = panel
                .child(item(
                    "Rename",
                    "character.cursor.ibeam",
                    Action::Rename(id.clone()),
                ))
                .child(item(
                    "Copy Folder Path",
                    "doc.on.doc",
                    Action::CopyPath(id.clone()),
                ))
                .child(item("Show in Finder", "folder", Action::Reveal(id.clone())))
                .child(divider())
                .child(state_action)
                .child(divider())
                .when(!session.is_archived, |panel| {
                    panel.child(item("Archive", "archivebox", Action::Archive(id.clone())))
                })
                .child(item(
                    "Delete Metadata…",
                    "trash",
                    Action::Delete(id.clone()),
                ));
        }
        Some(
            anchored()
                .position(menu.position)
                .snap_to_window_with_margin(px(8.))
                .child(panel)
                .into_any_element(),
        )
    }
}

fn divider() -> Div {
    div()
        .h(px(1.))
        .bg(rgb(WHITE).alpha(0.08))
        .mx(px(6.))
        .my(px(4.))
}

// Consume the press that closes a popup before a button below can act on it.
fn backdrop(cx: &mut Context<Simul>) -> Div {
    let dismiss = |s: &mut Simul, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Simul>| {
        cx.stop_propagation();
        if s.ui.dismiss() {
            cx.notify();
        }
    };
    div()
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(MouseButton::Left, cx.listener(dismiss))
        .on_mouse_down(MouseButton::Right, cx.listener(dismiss))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_dismisses_one_menu_at_a_time() {
        let mut ui = UiState {
            archive: true,
            menu: Some(Menu {
                id: "session".into(),
                folder: false,
                position: Point::default(),
            }),
            ..Default::default()
        };
        assert!(ui.dismiss());
        assert!(ui.archive && ui.menu.is_none());
        assert!(ui.dismiss());
        assert!(!ui.has_popup());
        assert!(!ui.dismiss());
    }
}
