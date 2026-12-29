use super::*;
use gpui::{Div, DragMoveEvent, Entity, Pixels, Point, Stateful, WeakEntity};
use simul::model::Session;

#[derive(Clone)]
pub(super) struct Source {
    id: String,
    owner: WeakEntity<Simul>,
    folder: Option<String>,
    header: bool,
}

impl Source {
    pub(super) fn session(session: &Session, folder: Option<&str>, cx: &Context<Simul>) -> Self {
        Self {
            id: session.id.clone(),
            owner: cx.weak_entity(),
            folder: folder.map(str::to_owned),
            header: false,
        }
    }

    pub(super) fn folder(anchor: &Session, folder: &str, cx: &Context<Simul>) -> Self {
        Self {
            id: anchor.id.clone(),
            owner: cx.weak_entity(),
            folder: Some(folder.to_owned()),
            header: true,
        }
    }
}

pub(super) fn preview(
    source: &Source,
    _: Point<Pixels>,
    _: &mut Window,
    cx: &mut App,
) -> Entity<Source> {
    cx.new(|_| source.clone())
}

impl Render for Source {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(owner) = self.owner.upgrade() else {
            return div();
        };
        let app = owner.read(cx);
        let Some(session) = app.model.get(&self.id) else {
            return div();
        };
        let nested = self.folder.is_some() && !self.header;
        let row = div()
            .flex()
            .items_center()
            .w(px(if nested {
                234. - 2. * sidebar::INSET
            } else {
                234.
            }))
            .rounded(px(sidebar::RADIUS))
            .bg(rgb(app.sidebar_color)
                .blend(rgb(WHITE).alpha(0.18))
                .alpha(0.95))
            .shadow_lg()
            .font_family(".SystemUIFont")
            .text_color(rgb(0xe5e6e8))
            .text_size(px(14.));
        if self.header
            && let Some(id) = self.folder.as_deref()
        {
            return row
                .h(px(sidebar::HEADER))
                .px(px(8.))
                .gap(px(12.))
                .text_size(px(11.))
                .child(app.symbol("folder", 10., SECONDARY))
                .child(sidebar::title(app.model.folder_title(id)));
        }
        row.h(px(app.row_height(window)))
            .pr(px(12.))
            .child(card::icon_column(
                nested,
                app.icon(&session.agent_id, 20.),
                None,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .line_height(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(sidebar::title(&session.title)),
                    )
                    .when(app.prefs.show_details, |el| {
                        el.child(app.card_directory(session, true))
                    }),
            )
    }
}

#[derive(PartialEq)]
pub(super) enum Target {
    Join(String),
    Reorder(String, bool),
    Within(String, bool),
    Leave(String, bool),
}

// Reorder inserts at the destination's original index. Moving down shifts
// every intervening card up one slot before insertion.
fn destination(from: usize, over: usize, above: bool) -> Option<usize> {
    let insertion = over + usize::from(!above);
    let to = insertion - usize::from(insertion > from);
    (from != to).then_some(to)
}

fn member_at(y: f32, heights: impl ExactSizeIterator<Item = f32>) -> Option<usize> {
    let last = heights.len().checked_sub(1)?;
    let mut bottom = sidebar::HEADER;
    for (index, height) in heights.enumerate() {
        bottom += height + sidebar::GAP;
        if y < bottom {
            return Some(index);
        }
    }
    Some(last)
}

impl Simul {
    fn drop_target(
        &self,
        source: &Source,
        position: Point<Pixels>,
        window: &Window,
    ) -> Option<Target> {
        let cards = &self.ui.cards;
        if !cards.bounds().contains(&position) {
            return None;
        }
        let y = position.y - cards.offset().y;
        let order = self.model.sidebar_order();
        let groups: Vec<_> = sidebar::groups(&order).collect();
        let from = groups
            .iter()
            .position(|g| g.iter().any(|s| s.id == source.id))?;
        let original = groups[from];
        if source.folder.as_ref()
            != original[0]
                .folder_id
                .as_ref()
                .filter(|_| original.len() > 1)
        {
            return None;
        }
        let mut over = 0;
        while over + 1 < groups.len()
            && y > cards.bounds_for_item(over)?.bottom() + px(sidebar::GAP / 2.)
        {
            over += 1;
        }
        let bounds = cards.bounds_for_item(over)?;
        let fraction = (y - bounds.top()) / bounds.size.height;
        if !source.header && from != over && fraction > 0.25 && fraction < 0.75 {
            return Some(Target::Join(groups[over][0].id.clone()));
        }
        if !source.header && source.folder.is_some() {
            let frame = cards.bounds_for_item(from)?;
            if y < frame.top() || y > frame.bottom() {
                return Some(Target::Leave(original[0].id.clone(), y < frame.top()));
            }
            let height = self.row_height(window);
            let index = member_at(
                f32::from(y - frame.top()),
                original
                    .iter()
                    .map(|session| self.card_height(&session.id, height)),
            )?;
            let at = original[index];
            let start = original.iter().position(|s| s.id == source.id)?;
            return (source.id != at.id).then(|| Target::Within(at.id.clone(), index < start));
        }
        let to = destination(from, over, fraction < 0.5)?;
        Some(Target::Reorder(groups[to][0].id.clone(), to < from))
    }

    pub(super) fn drop_hint(&self, id: &str, member: bool, cx: &App) -> Option<AnyElement> {
        if !cx.has_active_drag() {
            return None;
        }
        let accent = rgb(self.accent);
        let hint = div().absolute().left_0().right_0();
        let above = match self.ui.drop_target.as_ref()? {
            Target::Join(target) if !member && id == target => {
                return Some(
                    hint.top_0()
                        .bottom_0()
                        .rounded(px(sidebar::RADIUS))
                        .border(px(1.5))
                        .border_color(accent)
                        .into_any_element(),
                );
            }
            Target::Within(target, above) if member && id == target => *above,
            Target::Reorder(target, above) | Target::Leave(target, above)
                if !member && id == target =>
            {
                *above
            }
            _ => return None,
        };
        let line = hint.h(px(2.)).rounded_full().bg(accent);
        let offset = sidebar::GAP / 2. + 1.;
        Some(
            if above {
                line.top(px(-offset))
            } else {
                line.bottom(px(-offset))
            }
            .into_any_element(),
        )
    }
}

pub(super) fn drop_area(cards: Stateful<Div>, cx: &mut Context<Simul>) -> Stateful<Div> {
    cards
        .on_drag_move(cx.listener(|s, e: &DragMoveEvent<Source>, window, cx| {
            let position = e.event.position;
            if e.bounds.contains(&position) {
                let scroll = &s.ui.cards;
                let mut offset = scroll.offset();
                let step = px(6.);
                if position.y < e.bounds.top() + px(16.) {
                    offset.y = (offset.y + step).min(px(0.));
                } else if position.y > e.bounds.bottom() - px(16.) {
                    offset.y = (offset.y - step).max(-scroll.max_offset().y);
                }
                if scroll.offset() != offset {
                    scroll.set_offset(offset);
                    cx.notify();
                }
            }
            let target = s.drop_target(e.drag(cx), position, window);
            if s.ui.drop_target != target {
                s.ui.drop_target = target;
                cx.notify();
            }
        }))
        .on_drop(cx.listener(|s, source: &Source, window, cx| {
            // A cancelled drag never changes the model or the saved order.
            s.ui.drop_target = None;
            let Some(target) = s.drop_target(source, window.mouse_position(), window) else {
                return;
            };
            let id = source.id.clone();
            let action = match target {
                Target::Join(to) => Action::Join(id, to),
                Target::Reorder(to, _) => Action::Reorder(id, to),
                Target::Within(to, _) => Action::MoveInFolder(id, to),
                Target::Leave(_, above) => Action::LeaveFolder(id, above),
            };
            s.action(action, window, cx);
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_questions_move_the_drop_targets_in_both_row_sizes() {
        for height in [
            sidebar::row_height(904., true),
            sidebar::row_height(520., false),
        ] {
            let heights = [height + sidebar::NOTICE_HEIGHT, height, height];
            let second = sidebar::HEADER + heights[0] + sidebar::GAP;
            let third = second + height + sidebar::GAP;
            assert_eq!(member_at(second - 8., heights.into_iter()), Some(0));
            assert_eq!(member_at(second, heights.into_iter()), Some(1));
            assert_eq!(member_at(third - 1., heights.into_iter()), Some(1));
            assert_eq!(member_at(third, heights.into_iter()), Some(2));
        }
    }

    #[test]
    fn dropping_on_either_edge_of_your_own_card_keeps_its_position() {
        for from in 0..5 {
            assert_eq!(destination(from, from, true), None);
            assert_eq!(destination(from, from, false), None);
        }
    }

    #[test]
    fn reorder_compensates_for_the_slot_vacated_by_the_drag() {
        assert_eq!(destination(1, 2, true), None);
        assert_eq!(destination(1, 3, true), Some(2));
        assert_eq!(destination(1, 3, false), Some(3));
        assert_eq!(destination(3, 1, true), Some(1));
        assert_eq!(destination(3, 1, false), Some(2));
    }
}
