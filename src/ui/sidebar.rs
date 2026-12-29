use super::*;
use gpui::{ClickEvent, Div};
use simul::model::Session;

pub(super) const HEADER: f32 = 36.;
pub(super) const GAP: f32 = 8.;
pub(super) const INSET: f32 = 6.;
pub(super) const NOTICE_HEIGHT: f32 = 24.;
pub(super) const RADIUS: f32 = 14.;

// Keep card positions stable when sessions start, finish or go to sleep.
pub(super) fn row_height(window_height: f32, details: bool) -> f32 {
    let height = (window_height * 0.1).round().clamp(60., 78.);
    if details {
        height
    } else {
        (height - 20.).max(52.)
    }
}

// A folder with one awake session looks and behaves like a single card.
pub(super) fn groups<'a>(order: &'a [&'a Session]) -> impl Iterator<Item = &'a [&'a Session]> {
    order.chunk_by(|a, b| a.folder_id.is_some() && a.folder_id == b.folder_id)
}

impl Simul {
    pub(crate) fn sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let toolbar = self.toolbar(window, cx);
        let height = self.row_height(window);
        let mut cards = div()
            .id("cards")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.ui.cards)
            .gap(px(GAP))
            .px(px(8.))
            .pt(px(5.))
            .pb(px(8.));
        let order = self.model.sidebar_order();
        if order.is_empty() {
            cards = cards.child(self.empty_card(cx));
        }
        let mut next_slot = 1;
        for (index, sessions) in groups(&order).enumerate() {
            if self.ui.last_selected != self.model.selected
                && sessions
                    .iter()
                    .any(|s| Some(&s.id) == self.model.selected.as_ref())
            {
                self.ui.cards.scroll_to_item(index);
            }
            if sessions.len() > 1
                && let Some(id) = &sessions[0].folder_id
            {
                let collapsed = self.model.collapsed.contains(id);
                cards = cards.child(self.folder(id, sessions, next_slot, collapsed, height, cx));
                if !collapsed {
                    next_slot += sessions.len();
                }
            } else {
                cards = cards.child(self.card(sessions[0], next_slot, None, height, cx));
                next_slot += 1;
            }
        }
        if self.ui.last_selected != self.model.selected {
            self.ui.last_selected.clone_from(&self.model.selected);
        }

        let sleeping = self.model.sleeping();
        let archived = self.model.sessions.iter().filter(|s| s.is_archived).count();
        div()
            .id("sidebar")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(250.))
            .h_full()
            .pb(px(10.))
            .text_color(rgb(0xe5e6e8))
            .bg(rgb(self.sidebar_color))
            .child(toolbar)
            .child(drag::drop_area(cards, cx))
            .when(!sleeping.is_empty(), |view| {
                view.child(self.sleeping(&sleeping, cx))
            })
            .when(self.prefs.show_limits && !self.usage.is_empty(), |view| {
                view.child(self.limits(cx))
            })
            .when(archived > 0, |view| {
                view.child(self.archive_button(archived, cx))
            })
            .when_some(self.available_update.as_deref(), |view, version| {
                view.child(self.update_button(version, cx))
            })
            .into_any_element()
    }

    fn folder(
        &self,
        id: &str,
        sessions: &[&Session],
        slot: usize,
        collapsed: bool,
        height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = self.model.folder_title(id);
        let editing = self.rename_field(id, true, cx);
        let counts = if collapsed {
            self.counts(sessions)
        } else {
            status::Counts::default()
        };
        let waiting = counts.waiting;
        let urgent = collapsed && waiting > 0;
        let color = if urgent { status::AMBER } else { 0xd3d5da };
        let mut header = div()
            .id(format!("folder-{id}"))
            .role(Role::Button)
            .aria_label(title.to_owned())
            .aria_expanded(!collapsed)
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(HEADER))
            .gap(px(6.))
            .px(px(14.))
            .text_color(rgb(color))
            .text_size(px(12.))
            .line_height(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .rounded(px(12.))
            .hover(|style| style.bg(rgb(WHITE).alpha(0.04)))
            .child(self.symbol(
                if collapsed {
                    "chevron.right"
                } else {
                    "chevron.down"
                },
                8.,
                SECONDARY,
            ))
            .child(self.symbol("folder", 13., SECONDARY));
        if let Some(field) = editing {
            header = header.child(field);
        } else {
            let folder = id.to_owned();
            header = menu::context(header, id, true, cx)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_ellipsis_middle()
                        .child(title.to_owned()),
                )
                .tooltip(tip("Double-click to rename"))
                .on_drag(drag::Source::folder(sessions[0], id, cx), drag::preview)
                .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    s.action(Action::Collapse(folder.clone()), w, cx);
                    if e.click_count() == 2 {
                        s.action(Action::RenameFolder(folder.clone()), w, cx);
                    }
                }));
        }
        let unread = collapsed && sessions.iter().any(|s| self.attention.contains(&s.id));
        header = header
            .when(collapsed, |el| el.children(self.badges(id, counts, false)))
            .when(urgent, |el| {
                el.child(
                    div()
                        .flex_none()
                        .text_size(px(10.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("{waiting} waiting")),
                )
            })
            .when(unread && !urgent, |el| el.child(self.badge()))
            .child(
                div()
                    .flex_none()
                    .text_size(px(10.))
                    .text_color(rgb(SECONDARY))
                    .child(sessions.len().to_string()),
            );
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .rounded(px(16.))
            .bg(rgb(0).alpha(0.115))
            .child(header)
            .when(!collapsed, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(GAP))
                        .px(px(INSET))
                        .pb(px(INSET))
                        .children(
                            sessions
                                .iter()
                                .enumerate()
                                .map(|(i, s)| self.card(s, slot + i, Some(id), height, cx)),
                        ),
                )
            })
            .children(self.drop_hint(&sessions[0].id, false, cx))
            .into_any_element()
    }

    pub(super) fn row_height(&self, window: &Window) -> f32 {
        row_height(
            f32::from(window.viewport_size().height),
            self.prefs.show_details,
        )
    }

    pub(super) fn card_height(&self, id: &str, height: f32) -> f32 {
        if self
            .activity
            .cards
            .get(id)
            .and_then(|c| c.notice())
            .is_some()
        {
            height + NOTICE_HEIGHT
        } else {
            height
        }
    }

    pub(super) fn directory(&self, session: &Session, selected: bool) -> Div {
        div()
            .w_full()
            .truncate()
            .text_ellipsis_start()
            .text_size(px(10.5))
            .line_height(px(14.))
            .text_color(rgb(if selected { 0xc9ccd2 } else { SECONDARY }))
            .child(abbreviate(&session.working_directory, &self.home))
    }

    fn badge(&self) -> Div {
        div()
            .size(px(8.))
            .rounded_full()
            .bg(rgb(self.accent))
            .border(px(1.5))
            .border_color(rgb(0).alpha(0.35))
    }

    pub(super) fn rename_field(
        &self,
        id: &str,
        folder: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let rename = self
            .rename
            .as_ref()
            .filter(|r| r.folder == folder && r.id == id)?;
        Some(
            div()
                .flex_1()
                .min_w_0()
                .h(px(19.))
                .rounded(px(5.))
                .bg(rgb(0).alpha(0.22))
                .border_1()
                .border_color(rgb(self.accent).alpha(0.8))
                .child(rename.field.native.clone())
                .on_mouse_down_out(cx.listener(|s, _, w, cx| s.action(Action::FinishRename, w, cx)))
                .into_any_element(),
        )
    }
}

pub(super) fn title(text: &str) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_ellipsis_middle()
        .child(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use simul::model::Model;

    #[test]
    fn cards_use_extra_height_in_tall_windows() {
        assert_eq!(row_height(520., true), 60.);
        assert_eq!(row_height(705., true), 71.);
        assert_eq!(row_height(904., true), 78.);
        assert_eq!(row_height(1400., true), 78.);
        assert_eq!(row_height(520., false), 52.);
        assert_eq!(row_height(904., false), 58.);
    }

    #[test]
    fn sleeping_members_leave_single_cards_without_changing_folder_membership() {
        let mut first = Session::new("One", "/tmp", "shell", false);
        let mut second = Session::new("Two", "/tmp", "shell", false);
        first.folder_id = Some("group".into());
        second.folder_id = first.folder_id.clone();
        let id = second.id.clone();
        let mut model = Model::new(vec![
            first,
            Session::new("Three", "/tmp", "shell", false),
            second,
            Session::new("Four", "/tmp", "shell", false),
        ]);
        let sizes = |model: &Model| {
            groups(&model.sidebar_order())
                .map(<[_]>::len)
                .collect::<Vec<_>>()
        };
        assert_eq!(sizes(&model), [2, 1, 1]);
        model.sleep(&id);
        assert_eq!(sizes(&model), [1, 1, 1]);
        model.select(&id);
        assert_eq!(sizes(&model), [2, 1, 1]);
    }
}
