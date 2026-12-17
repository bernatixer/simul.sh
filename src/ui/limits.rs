use super::*;
use gpui::relative;
use simul::{
    model::{agent_name, now},
    usage::{AgentUsage, UsageWindow},
};

fn countdown(seconds: f64) -> String {
    let minutes = (seconds / 60.) as u64;
    let hours = minutes / 60;
    if minutes < 60 {
        format!("{}m", minutes.max(1))
    } else if hours < 24 {
        if minutes.is_multiple_of(60) {
            format!("{hours}h")
        } else {
            format!("{hours}h {}m", minutes % 60)
        }
    } else if hours.is_multiple_of(24) {
        format!("{}d", hours / 24)
    } else {
        format!("{}d {}h", hours / 24, hours % 24)
    }
}

fn tooltip_text(agent: &str, updated: Option<f64>, usage: &UsageWindow, time: f64) -> String {
    let mut parts = vec![format!(
        "{} · {} limit · {}% used",
        agent_name(agent),
        usage.label,
        usage.percent.round()
    )];
    match usage.resets_at {
        Some(when) if when > time => {
            let at = footer::local_date(when, "%a %H:%M");
            parts.push(format!("resets {at} (in {})", countdown(when - time)));
        }
        None => parts.push("no active window".into()),
        _ => {}
    }
    if let Some(updated) = updated {
        let age = footer::age(time - updated);
        parts.push(if age == "now" {
            "updated now".into()
        } else {
            format!("updated {age} ago")
        });
    }
    parts.join(" · ")
}

impl Simul {
    pub(super) fn limits(&self, cx: &mut Context<Self>) -> AnyElement {
        let time = now();
        let collapsed = self.prefs.limits_collapsed;
        let summary = div().flex().gap(px(8.)).when(collapsed, |el| {
            el.children(self.usage.iter().map(|agent| {
                let peak = agent.windows.iter().map(|w| w.percent).fold(0., f64::max);
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .child(self.icon(&agent.agent_id, 12.))
                    .child(format!("{}%", peak.round()))
            }))
        });
        self.section("Limits", summary, collapsed, Action::ToggleLimits, cx)
            .gap(px(6.))
            .when(!collapsed, |el| {
                el.children(self.usage.iter().map(|agent| {
                    let threshold = if agent.agent_id == "claude" {
                        900.
                    } else {
                        86_400.
                    };
                    let stale = agent.updated_at.is_none_or(|t| time - t > threshold);
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .h(px(12.))
                        .child(
                            div()
                                .relative()
                                .flex_none()
                                .size(px(12.))
                                .child(self.icon(&agent.agent_id, 12.))
                                .when(stale, |logo| {
                                    logo.child(
                                        div()
                                            .absolute()
                                            .bottom(px(-2.))
                                            .right(px(-2.))
                                            .size(px(4.))
                                            .rounded_full()
                                            .bg(rgb(ORANGE)),
                                    )
                                }),
                        )
                        .children(
                            agent
                                .windows
                                .iter()
                                .map(|usage| self.usage_bar(agent, usage, time, cx)),
                        )
                }))
            })
            .into_any_element()
    }

    fn usage_bar(
        &self,
        agent: &AgentUsage,
        usage: &UsageWindow,
        time: f64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = format!("{}.{}", agent.agent_id, usage.label);
        let reset = usage
            .resets_at
            .filter(|at| *at > time && self.ui.hovered_limit.as_ref() == Some(&key));
        let color = if usage.percent < 70. {
            SECONDARY
        } else if usage.percent < 90. {
            ORANGE
        } else {
            RED
        };
        let meter = if let Some(at) = reset {
            div()
                .flex_1()
                .min_w_0()
                .text_center()
                .text_color(rgb(0xe5e6e8))
                .text_size(px(9.))
                .whitespace_nowrap()
                .child(format!("↻ {}", countdown(at - time)))
        } else {
            div()
                .flex_1()
                .h(px(4.))
                .rounded_full()
                .bg(rgb(WHITE).alpha(0.08))
                .child(
                    div()
                        .h_full()
                        .min_w(px(3.))
                        .w(relative((usage.percent / 100.).clamp(0., 1.) as f32))
                        .rounded_full()
                        .bg(rgb(color)),
                )
        };
        let agent_id = agent.agent_id.clone();
        let updated = agent.updated_at;
        let usage = usage.clone();
        div()
            .id(key.clone())
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .text_size(px(9.5))
            .line_height(px(12.))
            .child(div().flex_none().child(usage.label.clone()))
            .child(meter)
            .child(
                div()
                    .flex_none()
                    .child(format!("{}%", usage.percent.round())),
            )
            .tooltip(move |_, cx| {
                cx.new(|_| Tooltip(tooltip_text(&agent_id, updated, &usage, now())))
                    .into()
            })
            .on_hover(cx.listener(move |s, hovered: &bool, _, cx| {
                let current = &mut s.ui.hovered_limit;
                if *hovered != (current.as_ref() == Some(&key)) {
                    *current = hovered.then(|| key.clone());
                    cx.notify();
                }
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_keeps_the_two_largest_units() {
        for (minutes, expected) in [
            (0, "1m"),
            (59, "59m"),
            (60, "1h"),
            (61, "1h 1m"),
            (23 * 60 + 59, "23h 59m"),
            (24 * 60 + 59, "1d"),
            (25 * 60, "1d 1h"),
        ] {
            assert_eq!(countdown(f64::from(minutes) * 60.), expected);
        }
    }

    #[test]
    fn idle_limit_tooltips_distinguish_inactive_windows_from_current_readings() {
        let usage = UsageWindow {
            label: "5h".into(),
            percent: 0.,
            resets_at: None,
        };
        let label = tooltip_text("codex", Some(42.), &usage, 42.);
        assert!(label.contains("no active window"));
        assert!(label.ends_with("updated now"));
    }
}
