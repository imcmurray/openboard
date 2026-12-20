//! 🧭 Popup menus: where they open, how the keyboard moves through them, and what they list.

use crate::board::lane_move_index;
use crate::model::{Lane, Status};

/// Gap kept between a menu and the viewport edge.
pub const MARGIN: f64 = 8.0;

/// Gap between a button and the menu under it.
const BUTTON_GAP: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// At the pointer (right-click) or a point inside a focused card (keyboard).
    Point { x: f64, y: f64 },
    /// Under a button; flips above it near the bottom edge.
    Below(Rect),
}

/// Top-left corner for a menu of `size` (w, h) in a viewport of `viewport` (w, h).
pub fn place(anchor: Anchor, size: (f64, f64), viewport: (f64, f64)) -> (f64, f64) {
    let (width, height) = size;
    let (right, bottom) = (viewport.0 - MARGIN, viewport.1 - MARGIN);
    let (left, top) = match anchor {
        Anchor::Point { x, y } => {
            (if x + width > right { x - width } else { x }, if y + height > bottom { y - height } else { y })
        }
        Anchor::Below(button) => {
            let under = button.top + button.height + BUTTON_GAP;
            (
                if button.left + width > right { button.left + button.width - width } else { button.left },
                if under + height > bottom { button.top - BUTTON_GAP - height } else { under },
            )
        }
    };
    (within(left, width, viewport.0), within(top, height, viewport.1))
}

/// The point of the trigger relative to the menu's top-left `placed`, clamped to the menu's `size`.
pub fn origin(anchor: Anchor, placed: (f64, f64), size: (f64, f64)) -> (f64, f64) {
    let (x, y) = match anchor {
        Anchor::Point { x, y } => (x, y),
        Anchor::Below(button) => (button.left + button.width / 2.0, button.top + button.height / 2.0),
    };
    let axis = |at: f64, placed: f64, size: f64| {
        let relative = at - placed;
        if !relative.is_finite() || !size.is_finite() || size <= 0.0 { 0.0 } else { relative.clamp(0.0, size) }
    };
    (axis(x, placed.0, size.0), axis(y, placed.1, size.1))
}

/// "<x>px <y>px", each rounded to a whole number, e.g. "12px 0px".
pub fn origin_css(origin: (f64, f64)) -> String {
    let whole = |value: f64| if value.is_finite() { value.round() + 0.0 } else { 0.0 };
    format!("{}px {}px", whole(origin.0), whole(origin.1))
}

fn within(at: f64, size: f64, viewport: f64) -> f64 {
    let last = viewport - size - MARGIN;
    if last < MARGIN { MARGIN } else { at.clamp(MARGIN, last) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Next,
    Previous,
    First,
    Last,
}

/// The index of the item focus moves to, skipping disabled items (`enabled[i] == false`) and
/// wrapping at the ends; None when no item is enabled.
pub fn step(enabled: &[bool], current: Option<usize>, step: Step) -> Option<usize> {
    let count = enabled.len();
    if count == 0 {
        return None;
    }
    let forward = |from: usize| (0..count).map(|by| (from + by) % count).find(|&index| enabled[index]);
    let backward = |from: usize| (0..count).map(|by| (from + count - by) % count).find(|&index| enabled[index]);
    match step {
        Step::First => forward(0),
        Step::Last => backward(count - 1),
        Step::Next => forward(current.map_or(0, |current| current + 1)),
        Step::Previous => backward(current.map_or(count - 1, |current| (current + count - 1) % count)),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaneItem {
    Rename,
    CountsAs { current: Status },
    MoveLeft { enabled: bool },
    MoveRight { enabled: bool },
    Delete,
}

/// The lane menu for `lane_id`, in order. Empty for an unknown lane.
pub fn lane_items(lanes: &[Lane], lane_id: &str) -> Vec<LaneItem> {
    let Some(lane) = lanes.iter().find(|lane| lane.id == lane_id) else { return Vec::new() };
    let on_board = lane.status != Status::Backlog;
    let mut items = vec![LaneItem::Rename];
    if on_board {
        items.push(LaneItem::CountsAs { current: lane.status });
    }
    items.push(LaneItem::MoveLeft { enabled: lane_move_index(lanes, lane_id, -1).is_some() });
    items.push(LaneItem::MoveRight { enabled: lane_move_index(lanes, lane_id, 1).is_some() });
    if on_board {
        items.push(LaneItem::Delete);
    }
    items
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardItem {
    Open,
    /// Pin to or unpin from the sidebar.
    Pin {
        pinned: bool,
    },
    Status,
    Priority,
    Type,
    Labels,
    AssignToMe,
    Assignee,
    /// A submenu of every project: New Work Item there, linked to this one.
    CreateLinked,
    /// Admin only: a submenu of the other projects.
    MoveToProject,
    CopyId,
    Archive,
    Delete,
}

/// The card menu, in order.
pub fn card_items(is_admin: bool, has_labels: bool, assigned_to_me: bool, pinned: bool) -> Vec<CardItem> {
    [
        (CardItem::Open, true),
        (CardItem::Pin { pinned }, is_admin),
        (CardItem::Status, true),
        (CardItem::Priority, true),
        (CardItem::Type, true),
        (CardItem::Labels, has_labels),
        (CardItem::AssignToMe, !assigned_to_me),
        (CardItem::Assignee, true),
        (CardItem::CreateLinked, true),
        (CardItem::MoveToProject, is_admin),
        (CardItem::CopyId, true),
        (CardItem::Archive, true),
        (CardItem::Delete, is_admin),
    ]
    .into_iter()
    .filter_map(|(item, shown)| shown.then_some(item))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f64, f64) = (200.0, 300.0);
    const VIEWPORT: (f64, f64) = (1280.0, 720.0);

    fn lane(id: &str, status: Status, sort_order: i64) -> Lane {
        Lane { id: id.into(), name: id.into(), status, sort_order }
    }

    fn lanes() -> [Lane; 4] {
        [
            lane("backlog", Status::Backlog, 0),
            lane("todo", Status::Todo, 1),
            lane("doing", Status::Doing, 2),
            lane("done", Status::Done, 3),
        ]
    }

    fn button(left: f64, top: f64) -> Anchor {
        Anchor::Below(Rect { left, top, width: 24.0, height: 24.0 })
    }

    #[test]
    fn should_open_at_the_pointer_when_there_is_room() {
        assert_eq!(place(Anchor::Point { x: 100.0, y: 100.0 }, SIZE, VIEWPORT), (100.0, 100.0));
    }

    #[test]
    fn should_flip_left_of_the_pointer_near_the_right_edge() {
        assert_eq!(place(Anchor::Point { x: 1200.0, y: 100.0 }, SIZE, VIEWPORT), (1000.0, 100.0));
    }

    #[test]
    fn should_flip_above_the_pointer_near_the_bottom_edge() {
        assert_eq!(place(Anchor::Point { x: 100.0, y: 600.0 }, SIZE, VIEWPORT), (100.0, 300.0));
    }

    #[test]
    fn should_open_under_a_button_when_there_is_room() {
        assert_eq!(place(button(100.0, 50.0), SIZE, VIEWPORT), (100.0, 78.0));
    }

    #[test]
    fn should_align_with_the_buttons_right_edge_near_the_right_of_the_viewport() {
        assert_eq!(place(button(1240.0, 50.0), SIZE, VIEWPORT), (1064.0, 78.0));
    }

    #[test]
    fn should_open_above_a_button_near_the_bottom_edge() {
        assert_eq!(place(button(100.0, 680.0), SIZE, VIEWPORT), (100.0, 376.0));
    }

    #[test]
    fn should_keep_a_menu_that_fits_inside_the_margins() {
        for viewport in [VIEWPORT, (400.0, 640.0), (375.0, 640.0)] {
            for x in [0.0, viewport.0 / 2.0, viewport.0] {
                for y in [0.0, viewport.1 / 2.0, viewport.1] {
                    for anchor in [Anchor::Point { x, y }, button(x, y)] {
                        let (left, top) = place(anchor, SIZE, viewport);

                        assert!(left >= MARGIN && left <= viewport.0 - SIZE.0 - MARGIN, "{anchor:?} {viewport:?}");
                        assert!(top >= MARGIN && top <= viewport.1 - SIZE.1 - MARGIN, "{anchor:?} {viewport:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn should_pin_a_menu_taller_than_the_viewport_to_the_top_margin() {
        let (_, top) = place(Anchor::Point { x: 100.0, y: 400.0 }, (200.0, 900.0), VIEWPORT);

        assert_eq!(top, MARGIN);
    }

    #[test]
    fn should_step_to_the_next_enabled_item_and_wrap() {
        let enabled = [false, true, false, true, false];

        assert_eq!(step(&enabled, Some(1), Step::Next), Some(3));
        assert_eq!(step(&enabled, Some(3), Step::Next), Some(1));
    }

    #[test]
    fn should_step_to_the_previous_enabled_item_and_wrap() {
        let enabled = [false, true, false, true, false];

        assert_eq!(step(&enabled, None, Step::Previous), Some(3));
        assert_eq!(step(&enabled, Some(1), Step::Previous), Some(3));
    }

    #[test]
    fn should_jump_to_the_first_and_last_enabled_items() {
        let enabled = [false, true, false, true, false];

        assert_eq!(step(&enabled, Some(3), Step::First), Some(1));
        assert_eq!(step(&enabled, Some(1), Step::Last), Some(3));
    }

    #[test]
    fn should_step_nowhere_when_no_item_is_enabled() {
        for direction in [Step::Next, Step::Previous, Step::First, Step::Last] {
            assert_eq!(step(&[false, false], None, direction), None);
            assert_eq!(step(&[], None, direction), None);
        }
    }

    #[test]
    fn should_list_the_first_board_lanes_menu_with_move_left_disabled() {
        assert_eq!(
            lane_items(&lanes(), "todo"),
            vec![
                LaneItem::Rename,
                LaneItem::CountsAs { current: Status::Todo },
                LaneItem::MoveLeft { enabled: false },
                LaneItem::MoveRight { enabled: true },
                LaneItem::Delete,
            ]
        );
    }

    #[test]
    fn should_offer_backlog_only_rename_and_disabled_moves() {
        assert_eq!(
            lane_items(&lanes(), "backlog"),
            vec![LaneItem::Rename, LaneItem::MoveLeft { enabled: false }, LaneItem::MoveRight { enabled: false }]
        );
    }

    #[test]
    fn should_have_no_menu_for_an_unknown_lane() {
        assert_eq!(lane_items(&lanes(), "missing"), vec![]);
    }

    #[test]
    fn should_list_every_card_item_in_order_for_an_admin() {
        assert_eq!(
            card_items(true, true, false, false),
            vec![
                CardItem::Open,
                CardItem::Pin { pinned: false },
                CardItem::Status,
                CardItem::Priority,
                CardItem::Type,
                CardItem::Labels,
                CardItem::AssignToMe,
                CardItem::Assignee,
                CardItem::CreateLinked,
                CardItem::MoveToProject,
                CardItem::CopyId,
                CardItem::Archive,
                CardItem::Delete,
            ]
        );
    }

    #[test]
    fn should_leave_out_card_items_that_do_not_apply() {
        assert_eq!(
            card_items(false, false, true, true),
            vec![
                CardItem::Open,
                CardItem::Status,
                CardItem::Priority,
                CardItem::Type,
                CardItem::Assignee,
                CardItem::CreateLinked,
                CardItem::CopyId,
                CardItem::Archive,
            ]
        );
    }

    #[test]
    fn should_offer_an_admin_to_unpin_a_pinned_task() {
        assert_eq!(card_items(true, false, false, true)[1], CardItem::Pin { pinned: true });
    }
}
