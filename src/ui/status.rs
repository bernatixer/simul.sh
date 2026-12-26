use super::*;
use gpui::Div;
use simul::{launch::feed::Notice, model::Session};

pub(super) const AMBER: u32 = 0xffd392;

#[derive(Default)]
pub(super) struct Counts {
    agents: usize,
    shells: usize,
    pub waiting: usize,
    agent_names: Vec<String>,
    shell_names: Vec<String>,
}

impl Simul {
    pub(super) fn counts(&self, sessions: &[&Session]) -> Counts {
        let mut counts = Counts::default();
        for session in sessions {
            let Some(card) = self.activity.cards.get(&session.id) else {
                continue;
            };
            counts.agents += card.report.agents.len();
            counts.shells += card.shells();
            counts.waiting += usize::from(card.waiting());
            let label = |text: &str| {
                if sessions.len() > 1 {
                    format!("{} · {text}", session.title)
                } else {
                    text.to_owned()
                }
            };
            counts
                .agent_names
                .extend(card.report.agents.values().map(|name| label(name)));
            counts
                .shell_names
                .extend(card.report.shells.values().map(|name| label(name)));
            if session.agent_id == "codex" && card.shells() > 0 {
                counts
                    .shell_names
                    .push(label("Use /ps in Codex for details."));
            }
        }
        counts
    }

    pub(super) fn badges(&self, id: &str, counts: Counts, selected: bool) -> Option<Div> {
        if counts.agents == 0 && counts.shells == 0 {
            return None;
        }
        let tint = if selected { WHITE } else { 0xc0ccda };
        let chip = |name: &str, count: usize, icon: AnyElement, labels: Vec<String>| {
            let mut description = format!("{count} {name}{}", if count == 1 { "" } else { "s" });
            for label in labels.iter().take(8) {
                description.push('\n');
                description.push_str(label);
            }
            if labels.len() > 8 {
                description.push_str(&format!("\n{} more", labels.len() - 8));
            }
            div()
                .id(format!("{name}-{id}"))
                .aria_label(description.clone())
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .h(px(17.))
                .min_w(px(32.))
                .px(px(4.))
                .gap(px(4.))
                .text_size(px(10.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(tint))
                .line_height(px(14.))
                .bg(rgb(WHITE).alpha(if selected { 0.10 } else { 0.045 }))
                .border_1()
                .border_color(rgb(WHITE).alpha(0.05))
                .rounded(px(5.))
                .hover(|style| style.bg(rgb(WHITE).alpha(0.12)))
                .tooltip(tip(description))
                .child(icon)
                .child(count.to_string())
        };
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .when(counts.agents > 0, |row| {
                    row.child(chip(
                        "subagent",
                        counts.agents,
                        graphics::robot(tint),
                        counts.agent_names,
                    ))
                })
                .when(counts.shells > 0, |row| {
                    row.child(chip(
                        "open shell",
                        counts.shells,
                        self.symbol("terminal", 12., 0xc0ccda),
                        counts.shell_names,
                    ))
                }),
        )
    }

    pub(super) fn notice_row(&self, id: &str, notice: &Notice) -> AnyElement {
        let (icon, tint) = match notice {
            Notice::Approval(_) => ("lock", AMBER),
            Notice::Question(_) => ("bubble.left", AMBER),
            Notice::Issue(_) => ("exclamationmark.circle", 0xeda8a0),
        };
        let color = if notice.waiting() { AMBER } else { 0xcfd3da };
        div()
            .id(format!("notice-{id}"))
            .flex()
            .items_center()
            .gap(px(6.))
            .w_full()
            .h(px(20.))
            .pl(px(14.))
            .min_w_0()
            .text_color(rgb(color))
            .text_size(px(11.5))
            .line_height(px(16.))
            .tooltip(tip(notice.text().to_owned()))
            .child(self.symbol(icon, 13., tint))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(notice.text().to_owned()),
            )
            .into_any_element()
    }
}
