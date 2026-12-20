//! ✳️ Which status, priority, type, and module glyph to draw, and its color. The path data is ours,
//! on a 16×16 grid.

use crate::model::{Kind, Priority, Status};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusGlyph {
    DashedCircle,
    Circle,
    HalfCircle,
    CheckCircle,
}

pub fn status_glyph(status: Status) -> StatusGlyph {
    match status {
        Status::Backlog => StatusGlyph::DashedCircle,
        Status::Todo => StatusGlyph::Circle,
        Status::Doing => StatusGlyph::HalfCircle,
        Status::Done => StatusGlyph::CheckCircle,
    }
}

/// The filled left half of the In Progress circle.
pub const HALF_PATH: &str = "M8 2a6 6 0 0 0 0 12Z";
/// The check inside the Done circle, stroked in the surface color.
pub const CHECK_PATH: &str = "M5 8.2l2.1 2.1L11.2 6";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PriorityGlyph {
    Urgent,
    /// Three rising bars, `filled` of them in color (0 to 3).
    Bars {
        filled: u8,
    },
}

pub fn priority_glyph(priority: Priority) -> PriorityGlyph {
    match priority {
        Priority::Urgent => PriorityGlyph::Urgent,
        Priority::High => PriorityGlyph::Bars { filled: 3 },
        Priority::Medium => PriorityGlyph::Bars { filled: 2 },
        Priority::Low => PriorityGlyph::Bars { filled: 1 },
        Priority::None => PriorityGlyph::Bars { filled: 0 },
    }
}

/// The class added to the priority icon of a Done item.
pub const PRIORITY_MUTED_CLASS: &str = "priority-muted";

/// The class of a priority icon's span: `"priority priority-<word>"`, plus `" priority-muted"` when the
/// item is Done, so its glyph draws in the muted gray rather than its priority color.
pub fn priority_class(priority: Priority, status: Status) -> String {
    let mut class = format!("priority priority-{}", priority.word());
    if status == Status::Done {
        class.push(' ');
        class.push_str(PRIORITY_MUTED_CLASS);
    }
    class
}

/// The CSS color token of a priority.
pub fn priority_color(priority: Priority) -> &'static str {
    match priority {
        Priority::Urgent => "red",
        Priority::High => "orange",
        Priority::Medium => "yellow",
        Priority::Low => "blue",
        Priority::None => "muted",
    }
}

/// The "!" on the Urgent square, stroked in white.
pub const URGENT_PATH: &str = "M8 4.5v4.2M8 11.4v.1";

/// Stroked path data on a 16×16 grid: a checked square, a bug, a sparkle, and an arrow out of a
/// square.
pub fn kind_path(kind: Kind) -> &'static str {
    match kind {
        Kind::Task => {
            "M4 2.5h8A1.5 1.5 0 0 1 13.5 4v8a1.5 1.5 0 0 1-1.5 1.5H4A1.5 1.5 0 0 1 2.5 12V4A1.5 1.5 0 0 1 4 2.5Z\
             M5 8.2l2.1 2.1L11.2 6"
        }
        Kind::Bug => {
            "M5 7.5a3 3 0 0 1 6 0V10a3 3 0 0 1-6 0ZM6.3 4.8 5 2.8M9.7 4.8 11 2.8M5 8H2M11 8h3\
             M5 10.5 2.8 13M11 10.5l2.2 2.5M8 8v4.5"
        }
        Kind::Feature => "M6.5 3 8 7.5l4.5 1.5L8 10.5 6.5 15 5 10.5.5 9 5 7.5ZM12.5 1v5M10 3.5h5",
        Kind::Improvement => {
            "M7 3.5H4A1.5 1.5 0 0 0 2.5 5v7A1.5 1.5 0 0 0 4 13.5h7a1.5 1.5 0 0 0 1.5-1.5V9\
             M9.5 2.5h4v4M13.5 2.5 7.5 8.5"
        }
    }
}

/// The color token of a type.
pub fn kind_color(kind: Kind) -> &'static str {
    match kind {
        Kind::Task => "muted",
        Kind::Bug => "red",
        Kind::Feature => "purple",
        Kind::Improvement => "teal",
    }
}

/// A stroked bell: the dome and its clapper.
pub const BELL_PATH: &str =
    "M8 2.5A3.5 3.5 0 0 0 4.5 6c0 3-1.5 4-1.5 5h10c0-1-1.5-2-1.5-5A3.5 3.5 0 0 0 8 2.5ZM6.5 13.5a1.5 1.5 0 0 0 3 0";

/// Four filled squares.
pub const MODULE_PATH: &str = "M3 3h4v4H3zM9 3h4v4H9zM3 9h4v4H3zM9 9h4v4H9z";

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn should_draw_and_color_each_priority() {
        let cases = [
            (Priority::Urgent, PriorityGlyph::Urgent, "red"),
            (Priority::High, PriorityGlyph::Bars { filled: 3 }, "orange"),
            (Priority::Medium, PriorityGlyph::Bars { filled: 2 }, "yellow"),
            (Priority::Low, PriorityGlyph::Bars { filled: 1 }, "blue"),
            (Priority::None, PriorityGlyph::Bars { filled: 0 }, "muted"),
        ];
        for (priority, glyph, color) in cases {
            assert_eq!(priority_glyph(priority), glyph, "{priority:?}");
            assert_eq!(priority_color(priority), color, "{priority:?}");
        }
    }

    #[test]
    fn should_draw_each_status_as_the_mac_does() {
        assert_eq!(status_glyph(Status::Backlog), StatusGlyph::DashedCircle);
        assert_eq!(status_glyph(Status::Todo), StatusGlyph::Circle);
        assert_eq!(status_glyph(Status::Doing), StatusGlyph::HalfCircle);
        assert_eq!(status_glyph(Status::Done), StatusGlyph::CheckCircle);
    }

    #[test]
    fn should_give_each_type_its_own_path_and_color() {
        let paths: HashSet<&str> = Kind::ALL.into_iter().map(kind_path).collect();

        assert_eq!(paths.len(), 4);
        assert!(paths.iter().all(|path| !path.is_empty()));
        assert_eq!(Kind::ALL.map(kind_color), ["muted", "red", "purple", "teal"]);
    }
}
