use super::*;
use gpui::{Div, Pixels, ScrollStrategy, Stateful, uniform_list};
use simul::model::{Session, now};

const BUTTON_HEIGHT: f32 = 30.;
const BUTTON_GAP: f32 = 6.;

fn footer_button(
    id: &'static str,
    icon: AnyElement,
    label: impl IntoElement,
    value: String,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .flex()
        .flex_none()
        .items_center()
        .mx(px(8.))
        .mt(px(BUTTON_GAP))
        .px(px(10.))
        .gap(px(8.))
        .h(px(BUTTON_HEIGHT))
        .rounded(px(8.))
        .text_size(px(12.))
        .child(icon)
        .child(div().flex_1().child(label))
        .child(
            div()
                .max_w(px(86.))
                .truncate()
                .px(px(6.))
                .py(px(1.))
                .bg(rgb(WHITE).alpha(0.08))
                .rounded_full()
                .text_size(px(10.5))
                .line_height(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .child(value),
        )
}

pub(super) fn age(interval: f64) -> String {
    let minutes = (interval / 60.) as u64;
    let hours = minutes / 60;
    let days = hours / 24;
    match days {
        0 if minutes == 0 => "now".into(),
        0 if minutes < 60 => format!("{minutes}m"),
        0 => format!("{hours}h"),
        1..14 => format!("{days}d"),
        14..60 => format!("{}w", days / 7),
        60..365 => format!("{}mo", days / 30),
        _ => format!("{}y", days / 365),
    }
}

// Called by tooltip handlers only. Resolving the current time zone can read disk.
pub(super) fn local_date(seconds: f64, format: &str) -> String {
    let Ok(timestamp) = jiff::Timestamp::from_second(seconds as i64) else {
        return "unknown date".into();
    };
    timestamp
        .to_zoned(jiff::tz::TimeZone::system())
        .strftime(format)
        .to_string()
}

impl Simul {
    pub(super) fn section(
        &self,
        label: &'static str,
        summary: impl IntoElement,
        collapsed: bool,
        toggle: Action,
        cx: &mut Context<Self>,
    ) -> Div {
        let header = div()
            .id(label)
            .role(Role::Button)
            .aria_label(label)
            .aria_expanded(!collapsed)
            .flex()
            .items_center()
            .h(px(14.))
            .gap(px(6.))
            .text_size(px(10.))
            .line_height(px(14.))
            .tooltip(tip(format!(
                "{} {}",
                if collapsed { "Show" } else { "Hide" },
                label.to_lowercase()
            )))
            .child(
                div()
                    .flex_1()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label),
            )
            .child(summary)
            .child(self.symbol(
                if collapsed {
                    "chevron.right"
                } else {
                    "chevron.down"
                },
                8.,
                SECONDARY,
            ))
            .on_click(cx.listener(move |s, _, w, cx| s.action(toggle.clone(), w, cx)));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .mx(px(8.))
            .mt(px(6.))
            .px(px(10.))
            .py(px(8.))
            .rounded(px(8.))
            .bg(rgb(WHITE).alpha(0.03))
            .text_color(rgb(SECONDARY))
            .child(header)
    }

    pub(super) fn sleeping(&self, sessions: &[&Session], cx: &mut Context<Self>) -> AnyElement {
        let collapsed = self.prefs.sleeping_collapsed;
        self.section(
            "Sleeping",
            sessions.len().to_string(),
            collapsed,
            Action::ToggleSleeping,
            cx,
        )
        .gap(px(4.))
        .when(!collapsed, |el| {
            el.child(
                div()
                    .my(px(-2.))
                    .child(self.history_rows(sessions, px(144.), cx)),
            )
        })
        .into_any_element()
    }

    pub(super) fn archive_button(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let selected = !self.is_draft()
            && self
                .model
                .selected
                .as_deref()
                .and_then(|id| self.model.get(id))
                .is_some_and(|s| s.is_archived);
        let tint = if selected { 0xe6e6e8 } else { SECONDARY };
        let open = self.ui.archive;
        footer_button(
            "archive",
            self.symbol("archivebox", 11., tint),
            "Archive",
            count.to_string(),
        )
        .aria_label("Archive")
        .aria_expanded(open)
        .text_color(rgb(tint))
        .when(open || selected, |el| el.bg(rgb(WHITE).alpha(0.1)))
        .when(!open && !selected, |el| {
            el.hover(|style| style.bg(rgb(WHITE).alpha(0.06)))
        })
        .on_click(cx.listener(|s, _, _, cx| {
            s.ui.show_archive();
            cx.notify();
        }))
        .into_any_element()
    }

    pub(super) fn update_help(&self, version: &str) -> String {
        match self.ui.update_status.as_str() {
            _ if self.isolated => "View update details".to_owned(),
            "" => format!("Download Simul {version}"),
            "Restart now" => format!("Restart Simul to install {version}"),
            "Retry update" => "Retry download. See Settings → Updates for details.".to_owned(),
            value if value.ends_with('%') => format!("Downloading Simul {version} · {value}"),
            status => status.to_owned(),
        }
    }

    pub(super) fn update_button(&self, version: &str, cx: &mut Context<Self>) -> AnyElement {
        let accent = rgb(self.accent);
        let (label, detail) = match self.ui.update_status.as_str() {
            "" => ("Update available", version),
            value if value.ends_with('%') => ("Downloading…", value),
            status => (status, version),
        };
        footer_button(
            "update",
            self.symbol("arrow.up.circle.fill", 12., self.accent),
            label.to_owned(),
            detail.to_owned(),
        )
        .aria_label(format!("{label} {detail}"))
        .tooltip(tip(self.update_help(version)))
        .bg(accent.alpha(0.1))
        .hover(move |style| style.bg(accent.alpha(0.18)))
        .on_click(cx.listener(|s, _, w, cx| s.action(Action::Updates, w, cx)))
        .into_any_element()
    }

    pub(super) fn archive_panel(
        &self,
        sessions: &[&Session],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let size = window.viewport_size();
        let width = px(320.).min(size.width - px(16.));
        let height = px(420.).min(size.height - px(64.));
        let update_height = if self.available_update.is_some() {
            BUTTON_HEIGHT + BUTTON_GAP
        } else {
            0.
        };
        let count = match sessions.len() {
            1 => "1 session".to_owned(),
            n => format!("{n} sessions"),
        };
        div()
            .id("archive-panel")
            .occlude()
            .absolute()
            .left(px(254.).min(size.width - width - px(8.)))
            .bottom(px(10. + update_height))
            .flex()
            .flex_col()
            .w(width)
            .bg(rgb(0x303236))
            .text_color(rgb(0xe5e6e8))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(WHITE).alpha(0.13))
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(14.))
                    .h(px(37.))
                    .border_b_1()
                    .border_color(rgb(WHITE).alpha(0.1))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Archive"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(SECONDARY))
                            .child(count),
                    ),
            )
            .child(div().px(px(6.)).py(px(5.)).child(self.history_rows(
                sessions,
                height - px(10.),
                cx,
            )))
            .into_any_element()
    }

    fn history_rows(
        &self,
        sessions: &[&Session],
        max_height: Pixels,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (key, pitch, scroll) = if sessions.first().is_some_and(|s| s.is_archived) {
            ("archive-rows", px(46.), &self.ui.archive_rows)
        } else {
            ("sleeping-rows", px(24.), &self.ui.sleeping_rows)
        };
        let ids: Vec<_> = sessions.iter().map(|session| session.id.clone()).collect();
        if let Some(rename) = &self.rename
            && let Some(index) = ids.iter().position(|id| id == &rename.id)
        {
            scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        }
        let height = max_height.min(pitch * ids.len() as f32);
        // Resolve only the visible rows. An archive can span years of sessions.
        uniform_list(
            key,
            ids.len(),
            cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                let time = now();
                ids[range]
                    .iter()
                    .filter_map(|id| s.model.get(id))
                    .map(|session| {
                        div()
                            .w_full()
                            .h(pitch)
                            .flex()
                            .flex_col()
                            .justify_center()
                            .child(s.history_row(session, time, cx))
                    })
                    .collect()
            }),
        )
        .w_full()
        .h(height)
        .track_scroll(scroll)
        .into_any_element()
    }

    fn history_row(&self, session: &Session, time: f64, cx: &mut Context<Self>) -> AnyElement {
        let archived = session.is_archived;
        let selected = archived && self.model.selected.as_ref() == Some(&session.id);
        let when = if archived {
            session.archived_date()
        } else {
            session.slept_at.unwrap_or(time)
        };
        let editing = self.rename_field(&session.id, false, cx);
        let renaming = editing.is_some();
        let name = editing.unwrap_or_else(|| sidebar::title(&session.title).into_any_element());
        let label = if archived {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(1.))
                .text_size(px(12.5))
                .child(div().flex().w_full().line_height(px(17.)).child(name))
                .child(self.directory(session, selected))
                .into_any_element()
        } else {
            name
        };
        let row = div()
            .id(session.id.clone())
            .role(Role::Button)
            .aria_label(session.title.clone())
            .aria_selected(selected)
            .flex()
            .flex_none()
            .w_full()
            .items_center()
            .h(px(if archived { 44. } else { 20. }))
            .px(px(if archived { 8. } else { 4. }))
            .gap(px(if archived { 10. } else { 8. }))
            .rounded(px(6.))
            .text_size(px(11.5))
            .when(selected, |el| el.bg(rgb(WHITE).alpha(0.12)))
            .when(!selected, |el| {
                el.hover(|style| style.bg(rgb(WHITE).alpha(0.06)))
            })
            .child(
                div()
                    .flex_none()
                    .opacity(if archived { 1. } else { 0.6 })
                    .child(self.icon(&session.agent_id, if archived { 16. } else { 12. })),
            )
            .child(label)
            .child(
                div()
                    .flex_none()
                    .text_size(px(if archived { 10.5 } else { 10. }))
                    .text_color(rgb(SECONDARY))
                    .child(age(time - when)),
            );
        if renaming {
            return row.into_any_element();
        }
        let id = session.id.clone();
        menu::context(row, &id, false, cx)
            .tooltip(move |_, cx| {
                let date = local_date(when, "%b %-d, %Y at %H:%M");
                let help = if archived {
                    format!("Archived {date}")
                } else {
                    format!("Asleep since {date}. Select to wake.")
                };
                cx.new(|_| Tooltip(help)).into()
            })
            .on_click(cx.listener(move |s, _, w, cx| {
                s.action(Action::Select(id.clone()), w, cx);
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_ages_match_the_session_list() {
        for (minutes, expected) in [
            (0, "now"),
            (1, "1m"),
            (59, "59m"),
            (60, "1h"),
            (1440, "1d"),
            (14 * 1440, "2w"),
            (60 * 1440, "2mo"),
            (365 * 1440, "1y"),
        ] {
            assert_eq!(age(f64::from(minutes) * 60.), expected);
        }
    }
}
