use super::*;
use gpui::{Toggled, relative};
use simul::model::{AGENTS, agent_name};

impl Simul {
    pub(crate) fn new_session(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(draft) = self.draft.as_ref() else {
            return div().into_any_element();
        };
        // Keep the permission toggle in view at the window's minimum height.
        let compact = window.viewport_size().height < px(610.);
        let highlights = div().flex().gap(px(12.)).w_full().children(
            AGENTS.map(|(id, name)| self.agent_choice(id, name, draft.agent_id == id, cx)),
        );
        let directory = abbreviate(&draft.working_directory, &self.home);
        let location = div()
            .id("choose-directory")
            .role(Role::Button)
            .aria_label(format!(
                "Change the working directory, currently {directory}"
            ))
            .tooltip(tip("Change the working directory"))
            .flex()
            .items_center()
            .max_w(relative(1.))
            .gap(px(6.))
            .px(px(12.))
            .py(px(5.))
            .rounded_full()
            .bg(rgb(WHITE).alpha(0.06))
            .hover(|style| style.bg(rgb(WHITE).alpha(0.1)))
            .child(self.symbol("folder", 12., SECONDARY))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_ellipsis_start()
                    .text_size(px(12.))
                    .line_height(px(15.))
                    .text_color(rgb(SECONDARY))
                    .child(directory),
            )
            .child(self.symbol("chevron.down", 9., SECONDARY))
            .on_click(cx.listener(|s, _, w, cx| s.action(Action::ChooseDirectory, w, cx)));

        let checked = draft.skip_permissions;
        let permissions = div()
            .id("skip-permissions")
            .role(Role::CheckBox)
            .aria_label("Skip permission prompts")
            .aria_toggled(Toggled::from(checked))
            .tooltip(tip("Starts the agent with its dangerous-permissions flag. The agent can run commands without approval or sandbox prompts."))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(13.))
            .text_color(rgb(0xe5e6e8))
            .child(div().size(px(14.)).rounded(px(4.)).border_1()
                .flex().items_center().justify_center()
                .border_color(rgb(WHITE).alpha(0.18))
                .bg(if checked { rgb(self.accent) } else { rgb(WHITE).alpha(0.08) })
                .when(checked, |el| el.child(self.symbol("checkmark", 10., WHITE))))
            .child("Skip permission prompts")
            .on_click(cx.listener(|s, _, w, cx| s.action(Action::TogglePermissions, w, cx)));

        let name = agent_name(&draft.agent_id);
        let form = div()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .max_w(px(680.))
            .gap(px(if compact { 18. } else { 30. }))
            .child(graphics::dot_matrix(if compact { 120. } else { 150. }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .w_full()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(rgb(WHITE).alpha(0.35))
                            .child("N E W   S E S S I O N"),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(34.))
                            .children(self.draft_field.as_ref().map(|field| field.native.clone())),
                    )
                    .child(location),
            )
            .child(highlights)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(WHITE).alpha(0.4))
                            .child(format!("Press ↩ to start {name} · ⇥ to switch")),
                    )
                    .child(permissions),
            );

        div()
            .id("new-session")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .min_h(relative(1.))
                    .px(px(40.))
                    .py(px(if compact { 12. } else { 40. }))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(form),
            )
            .into_any_element()
    }

    fn agent_choice(
        &self,
        id: &'static str,
        name: &'static str,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let subtitle = match id {
            "claude" => "Anthropic",
            "codex" => "OpenAI",
            "opencode" => "Open source",
            _ => "Your login shell",
        };

        div()
            .id(id)
            .role(Role::Button)
            .aria_label(format!("Start {name}"))
            .aria_selected(selected)
            .tooltip(tip(format!("Start {name} in this directory")))
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .h(px(124.))
            .px(px(8.))
            .rounded(px(12.))
            .bg(rgb(WHITE).alpha(if selected { 0.07 } else { 0.04 }))
            .border(px(if selected { 1.5 } else { 1. }))
            .border_color(if selected {
                rgb(self.accent).alpha(0.7)
            } else {
                rgb(WHITE).alpha(0.1)
            })
            .hover(|style| {
                let style = style.bg(rgb(WHITE).alpha(0.10));
                if selected {
                    style
                } else {
                    style.border_color(rgb(WHITE).alpha(0.25))
                }
            })
            .child(self.icon(id, 32.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap(px(2.))
                    .text_center()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .text_color(rgb(0xe5e6e8))
                            .child(name),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .line_height(px(14.))
                            .text_color(rgb(SECONDARY))
                            .child(subtitle),
                    ),
            )
            .when(selected, |card| {
                card.child(
                    div()
                        .absolute()
                        .top(px(7.))
                        .right(px(7.))
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .bg(rgb(WHITE).alpha(0.08))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(SECONDARY))
                        .child("↩"),
                )
            })
            .on_click(cx.listener(move |s, _, w, cx| s.action(Action::Start(id.into()), w, cx)))
            .into_any_element()
    }

    pub(super) fn empty_card(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("empty-sidebar")
            .role(Role::Button)
            .aria_label("New session")
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .justify_center()
            .mt(px(4.))
            .h(px(140.))
            .gap(px(10.))
            .border_1()
            .border_dashed()
            .rounded(px(10.))
            .border_color(rgb(WHITE).alpha(0.14))
            .bg(rgb(WHITE).alpha(0.04))
            .hover(|s| {
                s.bg(rgb(WHITE).alpha(0.07))
                    .border_color(rgb(WHITE).alpha(0.25))
            })
            .child(graphics::dot_matrix(44.))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .child("New Session"),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(SECONDARY))
                    .child("⌘N"),
            )
            .on_click(cx.listener(|s, _, w, cx| s.action(Action::New(false), w, cx)))
            .into_any_element()
    }
}
