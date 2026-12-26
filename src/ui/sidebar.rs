use super::*;
use gpui::{ClickEvent, Div};
use simul::model::Session;

pub(super) const HEADER: f32 = 31.;
pub(super) const GAP: f32 = 5.;
pub(super) const HEIGHT: f32 = 57.;

// A folder with one awake session looks and behaves like a single card.
pub(super) fn groups<'a>(order: &'a [&'a Session]) -> impl Iterator<Item = &'a [&'a Session]> {
    order.chunk_by(|a, b| a.folder_id.is_some() && a.folder_id == b.folder_id)
}

impl Simul {
    pub(crate) fn sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let toolbar = self.toolbar(window, cx);
        let mut cards = div()
            .id("cards")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.ui.cards)
            .gap(px(6.))
            .px(px(8.))
            .pt(px(2.))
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
                cards = cards.child(self.folder(id, sessions, next_slot, collapsed, cx));
                if !collapsed {
                    next_slot += sessions.len();
                }
            } else {
                cards = cards.child(self.card(sessions[0], next_slot, None, cx));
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
        let color = if urgent { status::AMBER } else { 0xb6bac1 };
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
            .gap(px(5.))
            .px(px(10.))
            .text_color(rgb(color))
            .text_size(px(11.5))
            .line_height(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .rounded(px(9.))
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
            .child(self.symbol("folder", 12., SECONDARY));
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
            .rounded(px(11.))
            .bg(rgb(self.sidebar_color).blend(rgb(0).alpha(0.115)))
            .child(header)
            .when(!collapsed, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(GAP))
                        .px(px(GAP))
                        .pb(px(GAP))
                        .children(
                            sessions
                                .iter()
                                .enumerate()
                                .map(|(i, s)| self.card(s, slot + i, Some(id), cx)),
                        ),
                )
            })
            .children(self.drop_hint(&sessions[0].id, false, cx))
            .into_any_element()
    }

    pub(super) fn card_height(&self, id: &str) -> f32 {
        if self
            .activity
            .cards
            .get(id)
            .and_then(|c| c.notice())
            .is_some()
        {
            HEIGHT + 20.
        } else {
            HEIGHT
        }
    }

    fn card(
        &self,
        session: &Session,
        slot: usize,
        folder: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = &session.id;
        let selected = !self.is_draft() && self.model.selected.as_ref() == Some(id);
        let notice = self.activity.cards.get(id).and_then(|card| card.notice());
        let waiting = notice.is_some_and(|n| n.waiting());
        let unread = !waiting && self.attention.contains(id);
        let since = self.working.get(id).filter(|_| !waiting);
        let fill =
            rgb(self.sidebar_color).blend(rgb(WHITE).alpha(if selected { 0.13 } else { 0.035 }));
        let radius = px(if folder.is_some() { 8. } else { 10. });
        let tile = div()
            .size(px(32.))
            .flex_none()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .child(self.icon(&session.agent_id, 18.))
            .when(
                since.is_some() || (!waiting && self.is_launching(id)),
                |el| el.child(graphics::working_border(self.accent, cx.reduce_motion())),
            )
            .when(unread, |el| {
                el.child(self.badge().absolute().top(px(-3.)).right(px(-3.)))
            });
        let editing = self.rename_field(id, false, cx);
        let renaming = editing.is_some();
        let secondary = if selected { 0xc5c9d0 } else { SECONDARY };
        let heading = div()
            .flex()
            .items_center()
            .w_full()
            .gap(px(4.))
            .text_size(px(12.75))
            .line_height(px(17.))
            .text_color(rgb(if selected { WHITE } else { 0xe4e5e8 }))
            .font_weight(if selected || unread || waiting {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .child(editing.unwrap_or_else(|| title(&session.title).into_any_element()))
            .children(since.map(|since| {
                let seconds = since.elapsed().as_secs();
                let text = if seconds < 60 {
                    format!("{seconds}s")
                } else {
                    footer::age(seconds as f64)
                };
                div()
                    .flex_none()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(rgb(secondary))
                    .child(text)
            }));
        let mut badges = self.badges(id, self.counts(&[session]), selected);
        let under_time = since.is_some() && self.prefs.show_details;
        let labels = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(1.))
            .child(heading)
            .when(self.prefs.show_details, |labels| {
                labels.child(
                    div()
                        .flex()
                        .items_center()
                        .w_full()
                        .gap(px(4.))
                        .child(self.directory(session, selected).flex_1().min_w_0())
                        .when(under_time, |line| line.children(badges.take())),
                )
            });
        let content = div()
            .flex()
            .items_center()
            .w_full()
            .gap(px(8.))
            .h(px(36.))
            .child(
                div()
                    .w(px(6.))
                    .flex_none()
                    .text_size(px(9.5))
                    .line_height(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(secondary))
                    .when(slot <= 9, |n| n.child(slot.to_string())),
            )
            .child(tile)
            .child(labels)
            .children(badges);
        let name = notice.map_or_else(
            || session.title.clone(),
            |n| format!("{}, {}", session.title, n.text()),
        );
        let row = div()
            .id(id.clone())
            .role(Role::Button)
            .aria_label(name)
            .aria_selected(selected)
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .flex_none()
            .w_full()
            .h(px(self.card_height(id)))
            .px(px(if folder.is_some() { 8. } else { 13. }))
            .rounded(radius)
            .bg(fill)
            .hover(move |style| style.bg(fill.blend(rgb(WHITE).alpha(0.04))))
            .when(selected, |row| {
                row.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(radius)
                        .border_1()
                        .border_color(rgb(WHITE).alpha(0.09)),
                )
            })
            .child(content)
            .children(notice.map(|n| self.notice_row(id, n)))
            .children(self.drop_hint(id, folder.is_some(), cx));
        if renaming {
            return row.into_any_element();
        }
        let selected_id = id.clone();
        menu::context(row, id, false, cx)
            .tooltip(tip(format!("Started in {}", session.working_directory)))
            .on_drag(drag::Source::session(session, folder, cx), drag::preview)
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                cx.stop_propagation();
                let action =
                    if e.click_count() == 2 && s.model.selected.as_ref() == Some(&selected_id) {
                        Action::Rename(selected_id.clone())
                    } else {
                        Action::Select(selected_id.clone())
                    };
                s.action(action, w, cx);
            }))
            .into_any_element()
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
