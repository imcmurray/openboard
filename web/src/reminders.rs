//! 🔔 Reminders: what the task panel's Reminder section sets, a card's bell shows, and Home lists.
//!
//! A reminder fires on its date (the server does that) and then shows on Home until someone dismisses
//! or snoozes it. Dates are `YYYY-MM-DD`; "today" is the browser's own date.

use serde::{Deserialize, Serialize};

/// What a reminder does when its date comes, besides showing on Home.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Remind,
    Reopen,
    Copy,
}

impl Action {
    pub const ALL: [Action; 3] = [Action::Remind, Action::Reopen, Action::Copy];
}

/// One reminder, as `reminders` sends it. Fields this app doesn't use are ignored.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Reminder {
    pub id: String,
    /// None once the item is deleted.
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub task_key: String,
    #[serde(default)]
    pub title: String,
    pub remind_on: String,
    pub person: String,
    #[serde(default)]
    pub note: String,
    pub action: Action,
    #[serde(default)]
    pub repeat_months: u32,
    #[serde(default)]
    pub fired_at: Option<i64>,
    #[serde(default)]
    pub dismissed_at: Option<i64>,
    #[serde(default)]
    pub dismissed_by: String,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub created_by: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_fired_at: Option<i64>,
    #[serde(default)]
    pub last_fired_on: Option<String>,
    #[serde(default)]
    pub snoozed_from: Option<String>,
}

/// The quick picks next to the date: a label and the months it adds to today.
pub const QUICK_PICKS: [(&str, u32); 4] = [("1 month", 1), ("6 months", 6), ("1 year", 12), ("2 years", 24)];
/// The "Repeat every" choices: a label and its months (0 = no repeat).
pub const REPEATS: [(&str, u32); 6] =
    [("No repeat", 0), ("1 month", 1), ("3 months", 3), ("6 months", 6), ("1 year", 12), ("2 years", 24)];
/// How many days ahead Home's "Coming up" looks.
pub const COMING_UP_DAYS: i64 = 30;

/// `date` plus `months`; a day past the end of the month moves to its last day. None for an invalid date.
pub fn add_months(date: &str, months: u32) -> Option<String> {
    let (year, month, day) = parse(date)?;
    let index = year.checked_mul(12)?.checked_add(i64::from(month) - 1)?.checked_add(i64::from(months))?;
    let (year, month) = (index.div_euclid(12), (index.rem_euclid(12) + 1) as u32);
    if !(0..=9999).contains(&year) {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{:02}", day.min(days_in_month(year, month))))
}

/// `date` plus `days` (or minus, when negative). None for an invalid date.
pub fn add_days(date: &str, days: i64) -> Option<String> {
    let (year, month, day) = parse(date)?;
    let shifted = days_from_civil(year, month, day).checked_add(days)?;
    Some(crate::time::date(shifted.checked_mul(86_400_000)?))
}

/// The radio's label.
pub fn action_label(action: Action) -> &'static str {
    match action {
        Action::Remind => "Just remind me",
        Action::Reopen => "Bring this item back (keeps checklist ticks)",
        Action::Copy => "Create a new item (checklists unticked)",
    }
}

/// The action as the server spells it.
pub fn action_word(action: Action) -> &'static str {
    match action {
        Action::Remind => "remind",
        Action::Reopen => "reopen",
        Action::Copy => "copy",
    }
}

pub fn action_from_word(word: &str) -> Option<Action> {
    Action::ALL.into_iter().find(|action| action_word(*action) == word)
}

/// What the action does, in a few words, for a summary line.
fn action_phrase(action: Action) -> &'static str {
    match action {
        Action::Remind => "just remind",
        Action::Reopen => "bring the item back",
        Action::Copy => "create a new item",
    }
}

/// "No repeat", "1 year", or for months with no name of their own "18 months".
pub fn repeat_label(months: u32) -> String {
    match REPEATS.iter().find(|(_, value)| *value == months) {
        Some((label, _)) => (*label).to_string(),
        None => format!("{months} months"),
    }
}

/// The reminders Home lists as having come: fired, not dismissed, not snoozed; the newest first.
pub fn fired(reminders: &[Reminder]) -> Vec<Reminder> {
    let mut list: Vec<Reminder> = reminders
        .iter()
        .filter(|r| r.last_fired_at.is_some() && r.dismissed_at.is_none() && r.snoozed_from.is_none())
        .cloned()
        .collect();
    list.sort_by_key(|r| std::cmp::Reverse(r.last_fired_at));
    list
}

/// The reminders due from `today` through the next `COMING_UP_DAYS` days, soonest first. Fired and
/// snoozed ones are left out.
pub fn coming_up(reminders: &[Reminder], today: &str) -> Vec<Reminder> {
    let Some(last) = add_days(today, COMING_UP_DAYS) else { return Vec::new() };
    let mut list: Vec<Reminder> = reminders
        .iter()
        .filter(|r| {
            r.fired_at.is_none() && r.snoozed_from.is_none() && (today..=last.as_str()).contains(&r.remind_on.as_str())
        })
        .cloned()
        .collect();
    list.sort_by(|a, b| (&a.remind_on, a.created_at, &a.id).cmp(&(&b.remind_on, b.created_at, &b.id)));
    list
}

/// The item's reminder that hasn't fired yet, if any.
pub fn pending_for<'a>(reminders: &'a [Reminder], task_id: &str) -> Option<&'a Reminder> {
    reminders.iter().find(|r| r.task_id.as_deref() == Some(task_id) && r.fired_at.is_none())
}

/// The item's reminder in whatever state it is in.
pub fn for_task<'a>(reminders: &'a [Reminder], task_id: &str) -> Option<&'a Reminder> {
    reminders.iter().find(|r| r.task_id.as_deref() == Some(task_id))
}

/// One line about a reminder, for the panel when someone can only read it:
/// `2027-12-01 for Sam Lee: Renew the cert (create a new item, every 12 months)`.
pub fn summary(reminder: &Reminder) -> String {
    let mut text = format!("{} for {}", reminder.remind_on, reminder.person);
    if !reminder.note.is_empty() {
        text.push_str(&format!(": {}", reminder.note));
    }
    text.push_str(&format!(" ({}", action_phrase(reminder.action)));
    match reminder.repeat_months {
        0 => {}
        1 => text.push_str(", every month"),
        months => text.push_str(&format!(", every {months} months")),
    }
    text.push(')');
    text
}

fn parse(date: &str) -> Option<(i64, u32, u32)> {
    let bytes = date.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes.iter().enumerate().all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    if !shaped {
        return None;
    }
    let year: i64 = date[0..4].parse().ok()?;
    let month: u32 = date[5..7].parse().ok()?;
    let day: u32 = date[8..10].parse().ok()?;
    ((1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day)).then_some((year, month, day))
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 for a calendar date (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((i64::from(month) + 9) % 12) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reminder(task: Option<&str>, on: &str) -> Reminder {
        Reminder {
            id: format!("r-{on}-{}", task.unwrap_or("none")),
            task_id: task.map(Into::into),
            task_key: "WEB-12".into(),
            title: "Renew".into(),
            remind_on: on.into(),
            person: "Sam Lee".into(),
            note: "Renew the cert".into(),
            action: Action::Copy,
            repeat_months: 12,
            fired_at: None,
            dismissed_at: None,
            dismissed_by: String::new(),
            last_error: None,
            created_by: "Alex Kim".into(),
            created_at: 1,
            last_fired_at: None,
            last_fired_on: None,
            snoozed_from: None,
        }
    }

    fn came(mut reminder: Reminder, at: i64) -> Reminder {
        reminder.last_fired_at = Some(at);
        reminder
    }

    #[test]
    fn should_add_months_with_a_month_end_clamp() {
        assert_eq!(add_months("2020-01-31", 1).as_deref(), Some("2020-02-29"));
        assert_eq!(add_months("2021-01-31", 1).as_deref(), Some("2021-02-28"));
        assert_eq!(add_months("2020-12-15", 1).as_deref(), Some("2021-01-15"));
        assert_eq!(add_months("2024-02-29", 12).as_deref(), Some("2025-02-28"));
        assert_eq!(add_months("2021-02-30", 1), None);
        assert_eq!(add_months("soon", 1), None);
    }

    #[test]
    fn should_fill_the_date_from_each_quick_pick() {
        let dates: Vec<String> =
            QUICK_PICKS.iter().filter_map(|(_, months)| add_months("2026-12-17", *months)).collect();
        assert_eq!(dates, ["2027-01-17", "2027-06-17", "2027-12-17", "2028-12-17"]);
    }

    #[test]
    fn should_add_days_across_months_years_and_leap_days() {
        assert_eq!(add_days("2026-12-28", 7).as_deref(), Some("2027-01-04"));
        assert_eq!(add_days("2024-02-28", 1).as_deref(), Some("2024-02-29"));
        assert_eq!(add_days("2026-01-01", -1).as_deref(), Some("2025-12-31"));
        assert_eq!(add_days("2026-13-01", 1), None);
    }

    #[test]
    fn should_name_actions_and_repeats() {
        assert_eq!(action_label(Action::Remind), "Just remind me");
        assert_eq!(action_label(Action::Reopen), "Bring this item back (keeps checklist ticks)");
        assert_eq!(action_label(Action::Copy), "Create a new item (checklists unticked)");
        assert_eq!(Action::ALL.map(action_word), ["remind", "reopen", "copy"]);
        assert_eq!(action_from_word("copy"), Some(Action::Copy));
        assert_eq!(action_from_word("later"), None);
        assert_eq!(repeat_label(0), "No repeat");
        assert_eq!(repeat_label(12), "1 year");
        assert_eq!(repeat_label(18), "18 months");
    }

    #[test]
    fn should_list_fired_reminders_newest_first_without_dismissed_or_snoozed_ones() {
        let mut dismissed = came(reminder(Some("b"), "2027-01-02"), 5);
        dismissed.dismissed_at = Some(6);
        let mut snoozed = came(reminder(Some("c"), "2027-01-03"), 5);
        snoozed.snoozed_from = Some("2027-01-03".into());
        let list = [
            came(reminder(Some("a"), "2027-01-01"), 10),
            dismissed,
            snoozed,
            reminder(Some("d"), "2027-01-04"),
            came(reminder(None, "2027-01-05"), 20),
        ];

        let shown: Vec<Option<String>> = fired(&list).into_iter().map(|r| r.task_id).collect();

        assert_eq!(shown, [None, Some("a".to_string())]);
    }

    #[test]
    fn should_list_coming_up_from_today_through_day_30() {
        let mut fired_one = reminder(Some("f"), "2027-01-10");
        fired_one.fired_at = Some(1);
        let list = [
            reminder(Some("past"), "2026-12-16"),
            reminder(Some("today"), "2026-12-17"),
            reminder(Some("last"), "2027-01-16"),
            reminder(Some("late"), "2027-01-17"),
            reminder(Some("mid"), "2027-01-02"),
            fired_one,
        ];

        let shown: Vec<String> = coming_up(&list, "2026-12-17").into_iter().filter_map(|r| r.task_id).collect();

        assert_eq!(shown, ["today", "mid", "last"]);
    }

    #[test]
    fn should_find_an_items_reminder() {
        let mut done = reminder(Some("a"), "2027-01-01");
        done.fired_at = Some(1);
        let list = [done, reminder(Some("b"), "2027-01-02")];

        assert!(pending_for(&list, "a").is_none());
        assert_eq!(pending_for(&list, "b").map(|r| r.remind_on.as_str()), Some("2027-01-02"));
        assert!(for_task(&list, "a").is_some());
        assert!(for_task(&list, "z").is_none());
    }

    #[test]
    fn should_summarize_a_reminder() {
        assert_eq!(
            summary(&reminder(Some("a"), "2027-12-01")),
            "2027-12-01 for Sam Lee: Renew the cert (create a new item, every 12 months)"
        );
        let plain =
            Reminder { note: String::new(), action: Action::Remind, repeat_months: 0, ..reminder(None, "2027-12-01") };
        assert_eq!(summary(&plain), "2027-12-01 for Sam Lee (just remind)");
    }

    #[test]
    fn should_read_a_reminder_from_the_servers_json() {
        let json = r#"{"id": "x", "task_id": null, "remind_on": "2027-12-01", "person": "Sam Lee",
            "action": "reopen", "created_at": 5, "extra": true}"#;

        let read: Reminder = serde_json::from_str(json).unwrap();

        assert_eq!((read.action, read.task_id, read.repeat_months), (Action::Reopen, None, 0));
    }
}
