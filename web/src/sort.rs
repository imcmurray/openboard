//! ↕️ The order the board and List show their cards in. A view only: the stored order never changes.

use std::collections::HashMap;

use crate::cues::is_date;
use crate::model::{Priority, Status, Task};

/// Where this browser keeps the choice.
pub const SORT_KEY: &str = "openboard.sort";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// The order the cards were dragged into.
    #[default]
    Manual,
    PriorityHigh,
    PriorityLow,
    DueDate,
    Newest,
    Oldest,
    Updated,
}

impl Sort {
    /// In menu order.
    pub const ALL: [Sort; 7] =
        [Sort::Manual, Sort::PriorityHigh, Sort::PriorityLow, Sort::DueDate, Sort::Newest, Sort::Oldest, Sort::Updated];

    pub fn title(self) -> &'static str {
        match self {
            Sort::Manual => "Manual order",
            Sort::PriorityHigh => "Priority high to low",
            Sort::PriorityLow => "Priority low to high",
            Sort::DueDate => "Due date",
            Sort::Newest => "Newest first",
            Sort::Oldest => "Oldest first",
            Sort::Updated => "Recently updated",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Sort::Manual => "manual",
            Sort::PriorityHigh => "priority_high",
            Sort::PriorityLow => "priority_low",
            Sort::DueDate => "due",
            Sort::Newest => "newest",
            Sort::Oldest => "oldest",
            Sort::Updated => "updated",
        }
    }

    /// Manual for None or an unknown word.
    pub fn from_stored(text: Option<&str>) -> Sort {
        Sort::ALL.into_iter().find(|sort| Some(sort.word()) == text).unwrap_or_default()
    }

    /// Whether a lane of this status keeps its manual order under this sort.
    pub fn keeps_manual(self, status: Status) -> bool {
        match self {
            Sort::Manual => true,
            Sort::PriorityHigh | Sort::PriorityLow | Sort::DueDate => status == Status::Done,
            Sort::Newest | Sort::Oldest | Sort::Updated => false,
        }
    }
}

/// Urgent first; no priority last.
fn high_to_low(priority: Priority) -> i64 {
    match priority {
        Priority::Urgent => 0,
        Priority::High => 1,
        Priority::Medium => 2,
        Priority::Low => 3,
        Priority::None => 4,
    }
}

/// Low first; no priority still last.
fn low_to_high(priority: Priority) -> i64 {
    match priority {
        Priority::Low => 0,
        Priority::Medium => 1,
        Priority::High => 2,
        Priority::Urgent => 3,
        Priority::None => 4,
    }
}

/// Soonest first; no date, or one that can't be read, last.
fn due_key(task: &Task) -> (bool, &str) {
    match task.data.due_date.as_deref() {
        Some(due) if is_date(due) => (false, due),
        _ => (true, ""),
    }
}

/// `tasks` is one lane (or cell) in manual order. `activity` is `task_activity`'s map (ms since 1970).
pub fn sorted(tasks: Vec<Task>, sort: Sort, status: Status, activity: &HashMap<String, i64>) -> Vec<Task> {
    if sort.keeps_manual(status) {
        return tasks;
    }
    // Smallest first, so the latest times are negated.
    let rank = |task: &Task| match sort {
        Sort::Manual | Sort::DueDate => 0,
        Sort::PriorityHigh => high_to_low(task.data.priority),
        Sort::PriorityLow => low_to_high(task.data.priority),
        Sort::Newest => task.data.created_at.saturating_neg(),
        Sort::Oldest => task.data.created_at,
        Sort::Updated => activity.get(&task.data.id).copied().unwrap_or(task.data.created_at).saturating_neg(),
    };
    let mut tasks = tasks;
    // Stable, so what ties on both keys stays in manual order.
    tasks.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| due_key(a).cmp(&due_key(b))));
    tasks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::task_with;
    use serde_json::json;

    fn ids(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(|task| task.data.id.as_str()).collect()
    }

    #[test]
    fn should_order_ties_by_due_date_then_manual_order() {
        let tasks = vec![
            task_with("a", 1, json!({ "priority": "high" })),
            task_with("b", 2, json!({ "priority": "high", "due_date": "2026-12-20" })),
            task_with("c", 3, json!({ "priority": "high" })),
        ];

        let shown = sorted(tasks, Sort::PriorityHigh, Status::Todo, &HashMap::new());

        assert_eq!(ids(&shown), vec!["b", "a", "c"]);
    }

    #[test]
    fn should_keep_a_done_lane_manual_only_under_priority_and_due_date() {
        for sort in Sort::ALL {
            let manual = matches!(sort, Sort::Manual | Sort::PriorityHigh | Sort::PriorityLow | Sort::DueDate);

            assert_eq!(sort.keeps_manual(Status::Done), manual, "{sort:?}");
        }
    }

    #[test]
    fn should_read_back_every_stored_word() {
        for sort in Sort::ALL {
            assert_eq!(Sort::from_stored(Some(sort.word())), sort);
        }
        assert_eq!(Sort::from_stored(Some("sideways")), Sort::Manual);
        assert_eq!(Sort::from_stored(None), Sort::Manual);
    }
}
