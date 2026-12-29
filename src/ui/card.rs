use super::*;
use gpui::{ClickEvent, Div};
use simul::model::Session;
use std::time::Duration;

const UNREAD_BLUE: u32 = 0x80bfff;
const ICON_COLUMN_WIDTH: f32 = 52.;

fn elapsed(duration: Duration) -> String {
    if duration.as_secs() < 60 {
        "<1m".to_owned()
    } else {
        footer::age(duration.as_secs_f64())
    }
}

pub(super) fn icon_column(nested: bool, icon: impl IntoElement, shortcut: Option<Div>) -> Div {
    let inset = if nested { sidebar::INSET } else { 0. };
    div()
        .flex()
        .flex_none()
        .flex_col()
        .items_center()
        .justify_center()
        .w(px(ICON_COLUMN_WIDTH - inset))
        .h_full()
        .gap(px(3.))
        .child(icon)
        .children(shortcut)
}

impl Simul {
    pub(super) fn card_directory(&self, session: &Session, selected: bool) -> Div {
        self.directory(session, selected)
            .text_size(px(11.5))
            .line_height(px(16.))
    }

    pub(super) fn card(
        &self,
        session: &Session,
        slot: usize,
        folder: Option<&str>,
        height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = &session.id;
        let selected = !self.is_draft() && self.model.selected.as_ref() == Some(id);
        let notice = self.activity.cards.get(id).and_then(|card| card.notice());
        let waiting = notice.is_some_and(|n| n.waiting());
        let since = self.working.get(id).filter(|_| !waiting);
        let working = since.is_some() || (!waiting && self.is_launching(id));
        let unread = !waiting && !working && self.attention.contains(id);
        let nested = folder.is_some();
        let (paper, stroke) = if selected {
            (rgb(WHITE).alpha(0.16), rgb(0xdde0e5).alpha(0.48))
        } else if waiting {
            (
                rgb(status::AMBER).alpha(0.11),
                rgb(status::AMBER).alpha(0.24),
            )
        } else if unread {
            (rgb(0x398ff0).alpha(0.21), rgb(UNREAD_BLUE).alpha(0.48))
        } else {
            (
                rgb(WHITE).alpha(if nested { 0.025 } else { 0.055 }),
                rgb(WHITE).alpha(0.06),
            )
        };
        let fill = rgb(self.sidebar_color).blend(paper);
        let tile = div()
            .size(px(32.))
            .flex_none()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .child(self.icon(&session.agent_id, 20.))
            .when(working, |el| {
                el.child(graphics::working_border(self.accent, cx.reduce_motion()))
            })
            .when(unread, |el| {
                el.rounded(px(9.))
                    .bg(rgb(UNREAD_BLUE).alpha(0.19))
                    .border(px(1.5))
                    .border_color(rgb(UNREAD_BLUE))
            });
        let editing = self.rename_field(id, false, cx);
        let renaming = editing.is_some();
        let heading = div()
            .flex()
            .flex_1()
            .min_w_0()
            .text_size(px(14.5))
            .line_height(px(19.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(if unread { UNREAD_BLUE } else { 0xf6f6f9 }))
            .child(editing.unwrap_or_else(|| sidebar::title(&session.title).into_any_element()));
        let shortcut = (slot <= 9).then(|| {
            div()
                .flex_none()
                .min_w(px(17.))
                .text_right()
                .text_size(px(10.5))
                .font_weight(FontWeight::NORMAL)
                .line_height(px(14.))
                .text_color(rgb(0xb8bbc6))
                .child(format!("⌘{slot}"))
        });
        let (icon_shortcut, subtitle) = if self.prefs.show_details {
            (
                shortcut,
                self.card_directory(session, selected).flex_1().min_w_0(),
            )
        } else {
            (None, div().flex().flex_1().children(shortcut))
        };
        let details = div()
            .flex()
            .items_center()
            .w_full()
            .gap(px(5.))
            .h(px(19.))
            .child(subtitle)
            .children(since.map(|since| {
                div()
                    .flex_none()
                    .text_size(px(10.5))
                    .text_color(rgb(0xc0dafa))
                    .child(elapsed(since.elapsed()))
            }))
            .children(self.badges(id, self.counts(&[session]), selected));
        let labels = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .pr(px(12.))
            .gap(px(3.))
            .child(div().flex().w_full().child(heading))
            .child(details)
            .children(notice.map(|n| self.notice_row(id, n)));
        let mut name = session.title.clone();
        if unread {
            name.push_str(", unread");
        }
        if let Some(notice) = notice {
            name.push_str(", ");
            name.push_str(notice.text());
        }
        let row = div()
            .id(id.clone())
            .role(Role::Button)
            .aria_label(name)
            .aria_selected(selected)
            .relative()
            .flex()
            .items_center()
            .flex_none()
            .w_full()
            .h(px(self.card_height(id, height)))
            .rounded(px(if nested { 11. } else { sidebar::RADIUS }))
            .bg(fill)
            .border_1()
            .border_color(stroke)
            .shadow_sm()
            .hover(move |style| style.bg(fill.blend(rgb(WHITE).alpha(0.04))))
            .child(icon_column(nested, tile, icon_shortcut))
            .child(labels)
            .children(self.drop_hint(id, nested, cx));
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elapsed_time_never_ticks_in_seconds() {
        for (seconds, expected) in [
            (0, "<1m"),
            (59, "<1m"),
            (60, "1m"),
            (119, "1m"),
            (3600, "1h"),
        ] {
            assert_eq!(elapsed(Duration::from_secs(seconds)), expected);
        }
    }
}
