//! ⏰ What needs attention: overdue, due today, and stale.

use std::collections::HashMap;

use crate::model::{Status, Task};

const DAY: i64 = 24 * 60 * 60 * 1000;

/// An In Progress item counts as stale after this many days without a change.
pub const STALE_DAYS: i64 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DueState {
    /// No due date.
    None,
    /// A due date with nothing to flag: later than today, the item is Done, or a date that can't be read.
    Plain,
    /// Not Done and due today.
    Today,
    /// Not Done and due before today.
    Overdue,
}

/// Shaped like `YYYY-MM-DD`, so comparing as text compares the dates.
fn is_date(text: &str) -> bool {
    text.len() == 10
        && text.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// `today` and `due_date` are `YYYY-MM-DD`.
pub fn due_state(due_date: Option<&str>, status: Status, today: &str) -> DueState {
    let Some(due) = due_date else { return DueState::None };
    if status == Status::Done || !is_date(due) || !is_date(today) {
        return DueState::Plain;
    }
    match due.cmp(today) {
        std::cmp::Ordering::Less => DueState::Overdue,
        std::cmp::Ordering::Equal => DueState::Today,
        std::cmp::Ordering::Greater => DueState::Plain,
    }
}

/// `due_state(...) == DueState::Overdue` for the task.
pub fn is_overdue(task: &Task, today: &str) -> bool {
    due_state(task.data.due_date.as_deref(), task.data.status, today) == DueState::Overdue
}

/// Whole days since the task last changed, when it is In Progress (`Status::Doing`) and that is
/// `STALE_DAYS` or more; `None` otherwise. `activity` is `task_activity`'s map, `now` is ms since 1970.
pub fn stale_days(task: &Task, activity: &HashMap<String, i64>, now: i64) -> Option<i64> {
    if task.data.status != Status::Doing {
        return None;
    }
    let elapsed = now - activity.get(&task.data.id)?;
    (elapsed >= STALE_DAYS * DAY).then_some(elapsed / DAY)
}

/// `YYYY-MM-DD` from calendar parts (month 1–12), zero-padded: `ymd(2026, 3, 7)` is "2026-03-07".
pub fn ymd(year: u32, month: u32, day: u32) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::task_with;
    use serde_json::json;

    const NOW: i64 = 1_797_105_339_621;
    const TODAY: &str = "2026-12-12";

    /// `stale_days` for a task in `status` that last changed at `at`.
    fn stale(status: &str, at: i64) -> Option<i64> {
        let task = task_with("a", 1, json!({ "status": status }));
        stale_days(&task, &HashMap::from([("a".to_string(), at)]), NOW)
    }

    #[test]
    fn should_tell_the_due_state_from_the_date_and_status() {
        let cases = [
            (None, Status::Todo, TODAY, DueState::None),
            (Some("2026-12-11"), Status::Todo, TODAY, DueState::Overdue),
            (Some("2026-12-12"), Status::Doing, TODAY, DueState::Today),
            (Some("2026-12-13"), Status::Todo, TODAY, DueState::Plain),
            (Some("2026-12-01"), Status::Done, TODAY, DueState::Plain),
            (Some("2026-12-01"), Status::Backlog, TODAY, DueState::Overdue),
            (Some("2025-12-31"), Status::Todo, "2026-01-01", DueState::Overdue),
        ];

        for (due, status, today, expected) in cases {
            assert_eq!(due_state(due, status, today), expected, "{due:?} {status:?} on {today}");
        }
    }

    #[test]
    fn should_leave_a_date_it_cannot_read_plain() {
        for bad in ["", "2026-1-5", "soon"] {
            assert_eq!(due_state(Some(bad), Status::Todo, TODAY), DueState::Plain, "due {bad:?}");
            assert_eq!(due_state(Some("2026-12-01"), Status::Todo, bad), DueState::Plain, "today {bad:?}");
        }
    }

    #[test]
    fn should_call_a_task_overdue_exactly_when_its_due_state_is() {
        for status in ["backlog", "todo", "doing", "done"] {
            for due in [json!("2026-12-11"), json!("2026-12-12"), json!("2026-12-13"), json!(null)] {
                let task = task_with("a", 1, json!({ "status": status, "due_date": due }));
                let state = due_state(task.data.due_date.as_deref(), task.data.status, TODAY);

                assert_eq!(is_overdue(&task, TODAY), state == DueState::Overdue, "{status} {due}");
            }
        }
        assert!(is_overdue(&task_with("a", 1, json!({ "due_date": "2026-12-11" })), TODAY));
    }

    #[test]
    fn should_call_work_under_way_stale_from_five_whole_days() {
        assert_eq!(stale("doing", NOW - 5 * DAY), Some(5));
        assert_eq!(stale("doing", NOW - 5 * DAY + 1), None);
        assert_eq!(stale("doing", NOW - 9 * DAY - 1000), Some(9));
        assert_eq!(stale("doing", NOW + DAY), None);
    }

    #[test]
    fn should_only_call_work_under_way_stale() {
        for status in ["backlog", "todo", "done"] {
            assert_eq!(stale(status, NOW - 30 * DAY), None, "{status}");
        }
    }

    #[test]
    fn should_not_call_a_task_stale_before_its_activity_is_known() {
        let task = task_with("a", 1, json!({ "status": "doing" }));

        assert_eq!(stale_days(&task, &HashMap::new(), NOW), None);
    }

    #[test]
    fn should_write_a_date_with_leading_zeros() {
        assert_eq!(ymd(2026, 3, 7), "2026-03-07");
        assert_eq!(ymd(2026, 12, 31), "2026-12-31");
    }
}
