//! 🏠 The Home page's greeting, date, lists and project progress.

use crate::cues;
use crate::model::{Status, Task};
use crate::planning::{self, Progress};

pub const OVERDUE_LIMIT: usize = 8;
pub const WEEK_LIMIT: usize = 8;
pub const IN_PROGRESS_LIMIT: usize = 10;
/// Due this week runs from today through today + WEEK_DAYS, inclusive.
pub const WEEK_DAYS: i64 = 7;

/// "Good morning" for hours 5–11, "Good afternoon" for 12–17, else "Good evening" (0–4, 18–23, any other).
pub fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

/// "Sunday, December 13, 2026" for "2026-12-13"; None if `date` is not a valid YYYY-MM-DD.
pub fn full_date(date: &str) -> Option<String> {
    const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let days = planning::day_number(date)?;
    let mut parts = date.split('-').map(|part| part.parse::<usize>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    // 1970-01-01 was a Thursday.
    let weekday = WEEKDAYS[(days + 4).rem_euclid(7) as usize];
    Some(format!("{weekday}, {} {day}, {year}", MONTHS.get(month.checked_sub(1)?)?))
}

/// Open, not archived, with a valid due date.
fn dated(tasks: &[Task]) -> impl Iterator<Item = (i64, &Task)> {
    tasks
        .iter()
        .filter(|task| task.data.status != Status::Done && task.data.archived_at.is_none())
        .filter_map(|task| Some((planning::day_number(task.data.due_date.as_deref()?)?, task)))
}

/// The soonest due first, ties keeping their order, at most `limit`.
fn soonest(mut due: Vec<(i64, &Task)>, limit: usize) -> Vec<Task> {
    due.sort_by_key(|(day, _)| *day);
    due.into_iter().take(limit).map(|(_, task)| task.clone()).collect()
}

/// Open (status != Done), not archived (`archived_at` None), `cues::is_overdue`; stable-sorted by due
/// date ascending (input order breaks ties); at most OVERDUE_LIMIT.
pub fn overdue(tasks: &[Task], today: &str) -> Vec<Task> {
    soonest(dated(tasks).filter(|(_, task)| cues::is_overdue(task, today)).collect(), OVERDUE_LIMIT)
}

/// Open, not archived, valid due date d with today <= d <= add_days(today, WEEK_DAYS); stable-sorted by
/// due date ascending; at most WEEK_LIMIT. Empty if `today` is invalid.
pub fn due_this_week(tasks: &[Task], today: &str) -> Vec<Task> {
    let Some(first) = planning::day_number(today) else { return Vec::new() };
    soonest(dated(tasks).filter(|(day, _)| (first..=first + WEEK_DAYS).contains(day)).collect(), WEEK_LIMIT)
}

/// Not archived, status == Doing, in input order; at most IN_PROGRESS_LIMIT.
pub fn in_progress(tasks: &[Task]) -> Vec<Task> {
    tasks
        .iter()
        .filter(|task| task.data.status == Status::Doing && task.data.archived_at.is_none())
        .take(IN_PROGRESS_LIMIT)
        .cloned()
        .collect()
}

/// Progress::of the project's non-archived tasks (Done included). Open count = total - done.
pub fn project_progress(tasks: &[Task], project_id: &str) -> Progress {
    Progress::of(tasks.iter().filter(|task| task.data.project_id == project_id && task.data.archived_at.is_none()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::tests::task_with;

    #[test]
    fn should_greet_by_the_hour_and_name_the_day() {
        assert_eq!((greeting(4), greeting(5), greeting(12)), ("Good evening", "Good morning", "Good afternoon"));
        assert_eq!(full_date("2026-12-13").as_deref(), Some("Sunday, December 13, 2026"));
        assert_eq!(full_date("2026-02-30"), None);
    }

    #[test]
    fn should_split_overdue_from_this_week() {
        let tasks = [
            task_with("late", 1, json!({ "due_date": "2026-12-12" })),
            task_with("today", 2, json!({ "due_date": "2026-12-13" })),
        ];

        assert_eq!(overdue(&tasks, "2026-12-13")[0].data.id, "late");
        assert_eq!(due_this_week(&tasks, "2026-12-13")[0].data.id, "today");
    }
}
