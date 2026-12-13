//! 📊 The numbers and lists on a project's Overview, Modules, Labels, and Archived pages.

use std::cmp::Reverse;

use crate::cues;
use crate::model::{Status, Task};
use crate::time;

/// Due soon looks this many days ahead.
pub const DUE_SOON_DAYS: i64 = 14;
/// The most rows Due soon and Recently completed show.
pub const LIST_LIMIT: usize = 8;

const DAY: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

impl Progress {
    pub fn of<'a>(tasks: impl IntoIterator<Item = &'a Task>) -> Progress {
        tasks.into_iter().fold(Progress::default(), |progress, task| Progress {
            done: progress.done + usize::from(task.data.status == Status::Done),
            total: progress.total + 1,
        })
    }

    /// Done out of the total, rounded to the nearest whole percent (halves up); 0 for nothing.
    pub fn percent(self) -> u32 {
        if self.total == 0 {
            return 0;
        }
        ((self.done * 200 + self.total) / (self.total * 2)) as u32
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub open: usize,
    pub in_progress: usize,
    pub overdue: usize,
    pub done: usize,
}

pub fn stats(tasks: &[Task], today: &str) -> Stats {
    let count = |wanted: &dyn Fn(&Task) -> bool| tasks.iter().filter(|task| wanted(task)).count();
    Stats {
        open: count(&|task| task.data.status != Status::Done),
        in_progress: count(&|task| task.data.status == Status::Doing),
        overdue: count(&|task| cues::is_overdue(task, today)),
        done: count(&|task| task.data.status == Status::Done),
    }
}

/// Every status with its count, in the order Done, In Progress, To Do, Backlog; zero counts included.
pub fn status_counts(tasks: &[Task]) -> Vec<(Status, usize)> {
    [Status::Done, Status::Doing, Status::Todo, Status::Backlog]
        .into_iter()
        .map(|status| (status, tasks.iter().filter(|task| task.data.status == status).count()))
        .collect()
}

pub fn module_progress(tasks: &[Task], module_id: &str) -> Progress {
    Progress::of(tasks.iter().filter(|task| task.data.module_id.as_deref() == Some(module_id)))
}

pub fn label_progress(tasks: &[Task], label_id: &str) -> Progress {
    Progress::of(tasks.iter().filter(|task| task.data.label_ids.iter().any(|id| id == label_id)))
}

/// Howard Hinnant's `days_from_civil`: a calendar date to days since 1970-01-01.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Days since 1970-01-01 of a `YYYY-MM-DD` date; None if it isn't a valid one.
pub fn day_number(date: &str) -> Option<i64> {
    let mut parts = date.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    if !(0..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    // Writing the day back catches 30 February and anything not shaped `YYYY-MM-DD`.
    (time::date(days * DAY) == date).then_some(days)
}

/// `YYYY-MM-DD` plus `days` (may be negative); None if `date` isn't a valid date.
pub fn add_days(date: &str, days: i64) -> Option<String> {
    let at = day_number(date)?.checked_add(days)?.checked_mul(DAY)?;
    Some(time::date(at))
}

/// Open tasks due on or before `today` + `DUE_SOON_DAYS` (overdue included), soonest first, ties by
/// number, at most `LIST_LIMIT`. Empty when `today` isn't a valid date.
pub fn due_soon(tasks: &[Task], today: &str) -> Vec<Task> {
    let Some(last) = day_number(today).map(|today| today + DUE_SOON_DAYS) else { return Vec::new() };
    let mut due: Vec<(i64, &Task)> = tasks
        .iter()
        .filter(|task| task.data.status != Status::Done)
        .filter_map(|task| Some((day_number(task.data.due_date.as_deref()?)?, task)))
        .filter(|(day, _)| *day <= last)
        .collect();
    due.sort_by_key(|(day, task)| (*day, task.data.number));
    due.into_iter().take(LIST_LIMIT).map(|(_, task)| task.clone()).collect()
}

/// Done tasks, newest `completed_at` first (none counts as 0), ties by number descending, at most
/// `LIST_LIMIT`.
pub fn recently_completed(tasks: &[Task]) -> Vec<Task> {
    let mut done: Vec<&Task> = tasks.iter().filter(|task| task.data.status == Status::Done).collect();
    done.sort_by_key(|task| Reverse((task.data.completed_at.unwrap_or(0), task.data.number)));
    done.into_iter().take(LIST_LIMIT).cloned().collect()
}

/// Sorted by `archived_at` descending; none last; ties keep their order.
pub fn newest_archived_first(mut tasks: Vec<Task>) -> Vec<Task> {
    tasks.sort_by_key(|task| Reverse(task.data.archived_at));
    tasks
}

/// "0 items", "1 item", "2 items".
pub fn item_count(count: usize) -> String {
    if count == 1 { "1 item".to_string() } else { format!("{count} items") }
}

/// "3 of 5 done".
pub fn done_of(progress: Progress) -> String {
    format!("{} of {} done", progress.done, progress.total)
}
