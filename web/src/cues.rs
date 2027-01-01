//! ⏰ What needs attention: overdue, due today, stale, and new.

use std::collections::HashMap;

use crate::home::WEEK_DAYS;
use crate::model::{Status, Task};
use crate::planning::day_number;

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
pub(crate) fn is_date(text: &str) -> bool {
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

/// Not Done, with a valid due date from today through today + home::WEEK_DAYS, inclusive.
pub fn is_due_soon(due_date: Option<&str>, status: Status, today: &str) -> bool {
    let day = |text: &str| is_date(text).then(|| day_number(text)).flatten();
    match (due_date.and_then(day), day(today)) {
        (Some(due), Some(today)) => status != Status::Done && (today..=today + WEEK_DAYS).contains(&due),
        _ => false,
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

/// A new item's highlight fades out over this many hours.
pub const NEW_HOURS: i64 = 24;

const HOUR: i64 = 60 * 60 * 1000;

/// When a task arrived in its project (created, or moved in) and who brought it: `task_arrivals`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Arrival {
    pub at: i64,
    #[serde(default)]
    pub actor: String,
}

/// When a task was given to its current assignee, and by whom: `task_assignments`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Assignment {
    pub at: i64,
    #[serde(default)]
    pub actor: String,
    pub assignee: String,
}

/// How strongly to highlight a task that arrived in its project recently: 1 for its first hour, then
/// fading evenly to 0 at [`NEW_HOURS`]. None when it is older, when `me` brought it (you know about
/// your own items), or when nothing says when it arrived.
pub fn freshness(arrival: Option<&Arrival>, me: &str, now: i64) -> Option<f64> {
    let arrival = arrival?;
    if !me.is_empty() && arrival.actor == me {
        return None;
    }
    fade(arrival.at, now)
}

/// Like [`freshness`], for a task someone else assigned to `me`: it fades the same way. None when
/// it's assigned to someone else, or `me` assigned it to themselves.
pub fn assigned_freshness(assignment: Option<&Assignment>, me: &str, now: i64) -> Option<f64> {
    let assignment = assignment?;
    if me.is_empty() || assignment.assignee != me || assignment.actor == me {
        return None;
    }
    fade(assignment.at, now)
}

fn fade(at: i64, now: i64) -> Option<f64> {
    let age = (now - at).max(0);
    if age >= NEW_HOURS * HOUR {
        return None;
    }
    let fading = (age - HOUR).max(0) as f64 / ((NEW_HOURS - 1) * HOUR) as f64;
    Some(1.0 - fading)
}

/// The hover text of an item assigned to you: "Assigned to you · 2 h ago, by Sam".
pub fn assigned_title(assignment: &Assignment, now: i64) -> String {
    let when = crate::time::relative(now, assignment.at);
    if assignment.actor.is_empty() {
        format!("Assigned to you · {when}")
    } else {
        format!("Assigned to you · {when}, by {}", assignment.actor)
    }
}

/// The hover text of a new item: "New · 2 h ago, from Sam".
pub fn new_title(arrival: &Arrival, now: i64) -> String {
    let when = crate::time::relative(now, arrival.at);
    if arrival.actor.is_empty() { format!("New · {when}") } else { format!("New · {when}, from {}", arrival.actor) }
}

/// `YYYY-MM-DD` from calendar parts (month 1–12), zero-padded: `ymd(2026, 3, 7)` is "2026-03-07".
pub fn ymd(year: u32, month: u32, day: u32) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_highlight_an_item_someone_else_assigned_to_me() {
        let given = |actor: &str, assignee: &str, hours: i64| Assignment {
            at: NOW - hours * HOUR,
            actor: actor.into(),
            assignee: assignee.into(),
        };
        assert_eq!(assigned_freshness(Some(&given("Sam", "Ana", 0)), "Ana", NOW), Some(1.0));
        assert!(assigned_freshness(Some(&given("Sam", "Ana", 12)), "Ana", NOW).is_some_and(|fresh| fresh < 1.0));
        assert_eq!(assigned_freshness(Some(&given("Sam", "Ana", 24)), "Ana", NOW), None);
        assert_eq!(assigned_freshness(Some(&given("Ana", "Ana", 0)), "Ana", NOW), None);
        assert_eq!(assigned_freshness(Some(&given("Sam", "Lee", 0)), "Ana", NOW), None);
        assert_eq!(assigned_freshness(None, "Ana", NOW), None);
        assert!(assigned_title(&given("Sam", "Ana", 2), NOW).starts_with("Assigned to you · "));
        assert!(assigned_title(&given("Sam", "Ana", 2), NOW).ends_with(", by Sam"));
    }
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
    fn should_call_an_open_item_due_soon_from_today_through_a_week() {
        for (due, expected) in [
            (Some("2026-12-11"), false),
            (Some("2026-12-12"), true),
            (Some("2026-12-19"), true),
            (Some("2026-12-20"), false),
            (Some("soon"), false),
            (None, false),
        ] {
            assert_eq!(is_due_soon(due, Status::Todo, TODAY), expected, "{due:?}");
        }
        assert!(!is_due_soon(Some(TODAY), Status::Done, TODAY));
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

    fn arrived(hours_ago: f64, actor: &str) -> Arrival {
        Arrival { at: NOW - (hours_ago * HOUR as f64) as i64, actor: actor.to_string() }
    }

    #[test]
    fn should_highlight_others_new_items_fully_for_an_hour_then_fade_over_a_day() {
        let fresh = |hours: f64| freshness(Some(&arrived(hours, "Sam")), "Ian", NOW);
        assert_eq!(fresh(0.0), Some(1.0));
        assert_eq!(fresh(1.0), Some(1.0));
        assert!((fresh(12.5).unwrap() - 0.5).abs() < 1e-9);
        assert!(fresh(23.9).unwrap() < 0.01);
        assert_eq!(fresh(24.0), None);
        assert_eq!(fresh(-0.1), Some(1.0), "a clock a little ahead still counts as new");
    }

    #[test]
    fn should_not_highlight_your_own_or_unknown_arrivals() {
        assert_eq!(freshness(Some(&arrived(0.5, "Ian")), "Ian", NOW), None);
        assert_eq!(freshness(None, "Ian", NOW), None);
        assert_eq!(freshness(Some(&arrived(0.5, "")), "Ian", NOW), Some(1.0));
    }

    #[test]
    fn should_say_when_and_from_whom() {
        assert_eq!(new_title(&arrived(2.0, "Sam"), NOW), "New · 2 h ago, from Sam");
        assert_eq!(new_title(&arrived(0.0, ""), NOW), "New · just now");
    }
}
