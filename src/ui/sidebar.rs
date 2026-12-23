use super::*;
use gpui::{ClickEvent, Div};
use simul::model::Session;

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
            .gap(px(4.))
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
        let mut header = div()
            .id(format!("folder-{id}"))
            .role(Role::Button)
            .aria_label(title.to_owned())
            .aria_expanded(!collapsed)
            .flex()
            .items_center()
            .w_full()
            .h(px(22.))
            .gap(px(6.))
            .px(px(6.))
            .text_color(rgb(SECONDARY))
            .text_size(px(11.))
            .line_height(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .child(
                div()
                    .size(px(14.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.symbol(
                        if collapsed {
                            "chevron.right"
                        } else {
                            "chevron.down"
                        },
                        8.,
                        SECONDARY,
                    )),
            )
            .child(self.symbol("folder", 10., SECONDARY));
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
            .when(unread, |el| el.child(self.badge()))
            .child(div().text_size(px(10.)).child(sessions.len().to_string()));
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(4.))
            .p(px(3.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(WHITE).alpha(0.08))
            .child(header)
            .when(!collapsed, |el| {
                el.children(
                    sessions
                        .iter()
                        .enumerate()
                        .map(|(i, s)| self.card(s, slot + i, Some(id), cx)),
                )
            })
            .children(self.drop_hint(&sessions[0].id, false, cx))
            .into_any_element()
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
        let unread = self.attention.contains(id);
        let since = self.working.get(id);
        let accent = rgb(self.accent);
        let primary = rgb(0xe0e0e0);
        let contrast = if selected { rgb(0xe5e5e5) } else { primary };
        let mut fill =
            rgb(self.sidebar_color).blend(primary.alpha(if selected { 0.22 } else { 0.05 }));
        let stroke = if unread {
            fill = fill.blend(accent.alpha(0.10));
            accent.alpha(0.35)
        } else {
            contrast.alpha(if selected { 0.18 } else { 0.07 })
        };
        let tile = div()
            .size(px(36.))
            .flex_none()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .bg(contrast.alpha(if selected { 0.10 } else { 0.06 }))
            .child(self.icon(&session.agent_id, 20.))
            .when(since.is_some() || self.is_launching(id), |el| {
                el.child(graphics::working_border(self.accent, cx.reduce_motion()))
            })
            .when(unread, |el| {
                el.child(self.badge().absolute().top(px(-3.)).right(px(-3.)))
            });
        let editing = self.rename_field(id, false, cx);
        let renaming = editing.is_some();
        let heading = div()
            .flex()
            .items_center()
            .w_full()
            .gap(px(4.))
            .text_size(px(12.5))
            .line_height(px(17.))
            .text_color(rgb(if selected { 0xe5e6e8 } else { 0xe1e2e4 }))
            .font_weight(if selected || unread {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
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
                    .text_color(rgb(SECONDARY))
                    .child(text)
            }));
        let labels = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .child(heading)
            .when(self.prefs.show_details, |el| {
                el.relative()
                    .top(px(-1.5))
                    .child(self.directory(session, selected))
            });

        let row = div()
            .id(id.clone())
            .role(Role::Button)
            .aria_label(session.title.clone())
            .aria_selected(selected)
            .relative()
            .flex()
            .items_center()
            .flex_none()
            .w_full()
            .h(px(56.))
            .pl(px(6.))
            .pr(px(9.))
            .gap(px(8.))
            .rounded(px(8.))
            .border_1()
            .bg(fill)
            .border_color(stroke)
            .child(
                div()
                    .w(px(6.))
                    .flex_none()
                    .text_size(px(9.))
                    .line_height(px(12.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(if selected { 0xb4b5b9 } else { 0xa7a8ac }))
                    .when(slot <= 9, |n| n.child(slot.to_string())),
            )
            .child(tile)
            .child(labels)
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
            .text_color(rgb(if selected { 0xb4b5b9 } else { 0xa7a8ac }))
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
