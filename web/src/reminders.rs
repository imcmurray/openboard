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
    /// The reminder's dated notes, newest first.
    #[serde(default)]
    pub notes: Vec<Note>,
}

/// One line in a reminder's note log.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Note {
    pub id: String,
    #[serde(default)]
    pub author: String,
    /// Epoch milliseconds.
    #[serde(default)]
    pub created_at: i64,
    pub body: String,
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
pub fn action_phrase(action: Action) -> &'static str {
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

/// How many characters of the label the collapsed header shows.
pub const SUMMARY_LABEL_CHARS: usize = 40;

/// "no repeat", "every month", "every 3 months", "every year", "every 2 years", "every 18 months".
pub fn repeat_phrase(months: u32) -> String {
    match months {
        0 => "no repeat".to_string(),
        1 => "every month".to_string(),
        12 => "every year".to_string(),
        months if months / 12 * 12 == months => format!("every {} years", months / 12),
        months => format!("every {months} months"),
    }
}

/// The panel header's one line:
/// `Reminder · 2031-03-12 · just remind · Sam Lee · every year · Label`, or `Reminder · None`.
pub fn summary(reminder: Option<&Reminder>) -> String {
    let Some(reminder) = reminder else { return "Reminder · None".to_string() };
    let mut text = format!(
        "Reminder · {} · {} · {} · {}",
        reminder.remind_on,
        action_phrase(reminder.action),
        reminder.person,
        repeat_phrase(reminder.repeat_months)
    );
    let label = reminder.note.as_str();
    if !label.is_empty() {
        text.push_str(" · ");
        if label.chars().count() > SUMMARY_LABEL_CHARS {
            let cut: String = label.chars().take(SUMMARY_LABEL_CHARS).collect();
            text.push_str(cut.trim_end());
            text.push('…');
        } else {
            text.push_str(label);
        }
    }
    text
}

/// Whether the reminder has come and still waits on Home: fired, not dismissed, not snoozed.
pub fn is_due(reminder: &Reminder) -> bool {
    reminder.last_fired_at.is_some() && reminder.dismissed_at.is_none() && reminder.snoozed_from.is_none()
}

/// Where a reminder stands, for the Organization table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    Scheduled,
    Due,
    Dismissed,
    Error,
}

impl Status {
    pub const ALL: [Status; 4] = [Status::Scheduled, Status::Due, Status::Dismissed, Status::Error];

    pub fn title(self) -> &'static str {
        match self {
            Status::Scheduled => "Scheduled",
            Status::Due => "Due",
            Status::Dismissed => "Dismissed",
            Status::Error => "Error",
        }
    }
}

/// Error beats Dismissed beats Due beats Scheduled; a dismissed repeating reminder that re-armed
/// (never fired again) is Scheduled.
pub fn status(reminder: &Reminder) -> Status {
    if reminder.last_error.is_some() && reminder.dismissed_at.is_none() {
        Status::Error
    } else if reminder.dismissed_at.is_some() && reminder.fired_at.is_some() {
        Status::Dismissed
    } else if is_due(reminder) {
        Status::Due
    } else {
        Status::Scheduled
    }
}

/// The table's Status filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StatusChoice {
    #[default]
    NotDismissed,
    All,
    Only(Status),
}

/// What the table keeps; every field that is set must match.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TableFilter {
    /// A project key, e.g. "WEB".
    pub project: Option<String>,
    pub person: Option<String>,
    pub status: StatusChoice,
    pub action: Option<Action>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Date,
    Status,
    Item,
    Project,
    For,
    Action,
    Repeat,
    Label,
    Notes,
}

impl Column {
    pub const ALL: [Column; 9] = [
        Column::Date,
        Column::Status,
        Column::Item,
        Column::Project,
        Column::For,
        Column::Action,
        Column::Repeat,
        Column::Label,
        Column::Notes,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Column::Date => "Date",
            Column::Status => "Status",
            Column::Item => "Item",
            Column::Project => "Project",
            Column::For => "For",
            Column::Action => "Action",
            Column::Repeat => "Repeat",
            Column::Label => "Label",
            Column::Notes => "Notes",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub column: Column,
    pub descending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Sort { column: Column::Date, descending: false }
    }
}

impl Sort {
    /// Clicking the sorted column flips its direction; another column sorts ascending.
    pub fn clicked(self, column: Column) -> Sort {
        if column == self.column {
            Sort { column, descending: !self.descending }
        } else {
            Sort { column, descending: false }
        }
    }
}

/// The project part of an item key: `WEB-12` is `WEB`; a key with no `-` is returned whole.
pub fn project_key(task_key: &str) -> &str {
    task_key.rsplit_once('-').map_or(task_key, |(project, _)| project)
}

/// The number part of an item key: `WEB-12` is 12; 0 when there is none.
fn key_number(task_key: &str) -> u64 {
    task_key.rsplit_once('-').and_then(|(_, number)| number.parse().ok()).unwrap_or(0)
}

fn compare(a: &Reminder, b: &Reminder, column: Column) -> std::cmp::Ordering {
    let text = |value: &str| value.to_lowercase();
    let action = |r: &Reminder| Action::ALL.iter().position(|candidate| *candidate == r.action);
    let item = |r: &Reminder| (project_key(&r.task_key).to_string(), key_number(&r.task_key), r.title.clone());
    match column {
        Column::Date => a.remind_on.cmp(&b.remind_on),
        Column::Status => status(a).cmp(&status(b)),
        Column::Item => item(a).cmp(&item(b)),
        Column::Project => project_key(&a.task_key).cmp(project_key(&b.task_key)),
        Column::For => text(&a.person).cmp(&text(&b.person)),
        Column::Action => action(a).cmp(&action(b)),
        Column::Repeat => a.repeat_months.cmp(&b.repeat_months),
        Column::Label => text(&a.note).cmp(&text(&b.note)),
        Column::Notes => a.notes.len().cmp(&b.notes.len()),
    }
}

/// The rows the Organization table shows: those matching every set filter, sorted. Ties go by
/// date, creation time and id, ascending, whichever way the column runs.
pub fn table(reminders: &[Reminder], filter: &TableFilter, sort: Sort) -> Vec<Reminder> {
    let mut rows: Vec<Reminder> = reminders
        .iter()
        .filter(|r| {
            let status = status(r);
            filter.project.as_deref().is_none_or(|key| project_key(&r.task_key).eq_ignore_ascii_case(key))
                && filter.person.as_deref().is_none_or(|person| r.person == person)
                && match filter.status {
                    StatusChoice::NotDismissed => status != Status::Dismissed,
                    StatusChoice::All => true,
                    StatusChoice::Only(only) => status == only,
                }
                && filter.action.is_none_or(|action| r.action == action)
        })
        .cloned()
        .collect();
    rows.sort_by(|a, b| {
        let order = compare(a, b, sort.column);
        let order = if sort.descending { order.reverse() } else { order };
        order.then_with(|| (&a.remind_on, a.created_at, &a.id).cmp(&(&b.remind_on, b.created_at, &b.id)))
    });
    rows
}

/// Home's "· 3 notes" after a reminder's label; None when there are none.
pub fn notes_count_text(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("· 1 note".to_string()),
        count => Some(format!("· {count} notes")),
    }
}

/// Who may delete a note here: its author, or an admin (the server enforces the same rule).
pub fn can_delete_note(note: &Note, me: &str, admin: bool) -> bool {
    admin || note.author == me
}

/// One line about a reminder, for the panel when someone can only read it:
/// `2027-12-01 for Sam Lee: Renew the cert (create a new item, every 12 months)`.
pub fn description(reminder: &Reminder) -> String {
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
            notes: Vec::new(),
        }
    }

    fn keyed(key: &str, on: &str) -> Reminder {
        Reminder { id: format!("{key}-{on}"), task_key: key.into(), ..reminder(Some(key), on) }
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
    fn should_describe_a_reminder() {
        assert_eq!(
            description(&reminder(Some("a"), "2027-12-01")),
            "2027-12-01 for Sam Lee: Renew the cert (create a new item, every 12 months)"
        );
        let plain =
            Reminder { note: String::new(), action: Action::Remind, repeat_months: 0, ..reminder(None, "2027-12-01") };
        assert_eq!(description(&plain), "2027-12-01 for Sam Lee (just remind)");
    }

    #[test]
    fn should_summarize_a_reminder_for_the_header() {
        assert_eq!(summary(None), "Reminder · None");
        let plain = Reminder {
            note: String::new(),
            action: Action::Remind,
            repeat_months: 12,
            ..reminder(Some("a"), "2031-03-12")
        };
        assert_eq!(summary(Some(&plain)), "Reminder · 2031-03-12 · just remind · Sam Lee · every year");
        let long = format!("{} tail", "a".repeat(39));
        let cut = Reminder { note: long, ..plain.clone() };
        assert!(summary(Some(&cut)).ends_with(&format!(" · {}…", "a".repeat(39))), "{}", summary(Some(&cut)));
        let exact = Reminder { note: "b".repeat(SUMMARY_LABEL_CHARS), ..plain.clone() };
        assert!(summary(Some(&exact)).ends_with(&format!(" · {}", "b".repeat(40))));
        let sixty = Reminder { note: "c".repeat(60), ..plain };
        assert!(summary(Some(&sixty)).ends_with(&format!("{}…", "c".repeat(40))));
    }

    #[test]
    fn should_phrase_repeats() {
        let phrases = [0, 1, 3, 12, 24, 18, 36].map(repeat_phrase);
        assert_eq!(
            phrases,
            [
                "no repeat",
                "every month",
                "every 3 months",
                "every year",
                "every 2 years",
                "every 18 months",
                "every 3 years"
            ]
        );
    }

    #[test]
    fn should_tell_each_status() {
        let scheduled = reminder(Some("a"), "2027-01-01");
        assert_eq!(status(&scheduled), Status::Scheduled);
        let due = came(scheduled.clone(), 5);
        assert_eq!((status(&due), is_due(&due)), (Status::Due, true));
        let dismissed = Reminder { dismissed_at: Some(6), fired_at: Some(5), ..due.clone() };
        assert_eq!((status(&dismissed), is_due(&dismissed)), (Status::Dismissed, false));
        let errored = Reminder { last_error: Some("The item was deleted.".into()), ..due.clone() };
        assert_eq!(status(&errored), Status::Error);
        let rearmed = Reminder { dismissed_at: Some(6), fired_at: None, ..due };
        assert_eq!(status(&rearmed), Status::Scheduled);
        assert_eq!(Status::ALL.map(Status::title), ["Scheduled", "Due", "Dismissed", "Error"]);
    }

    #[test]
    fn should_filter_and_sort_the_table() {
        let dismissed = Reminder { dismissed_at: Some(6), fired_at: Some(5), ..came(keyed("WEB-1", "2027-01-05"), 5) };
        let alex = Reminder { person: "Alex Kim".into(), action: Action::Remind, ..keyed("API-3", "2027-01-03") };
        let list = [keyed("WEB-10", "2027-01-04"), keyed("WEB-2", "2027-01-02"), dismissed, alex];
        let keys = |rows: Vec<Reminder>| rows.into_iter().map(|r| r.task_key).collect::<Vec<_>>();
        let by = |filter: &TableFilter, sort: Sort| keys(table(&list, filter, sort));

        assert_eq!(by(&TableFilter::default(), Sort::default()), ["WEB-2", "API-3", "WEB-10"]);
        let all = TableFilter { status: StatusChoice::All, ..Default::default() };
        assert_eq!(by(&all, Sort::default().clicked(Column::Date)), ["WEB-1", "WEB-10", "API-3", "WEB-2"]);
        let only = TableFilter { status: StatusChoice::Only(Status::Dismissed), ..Default::default() };
        assert_eq!(by(&only, Sort::default()), ["WEB-1"]);
        let web = TableFilter { project: Some("web".into()), ..Default::default() };
        assert_eq!(by(&web, Sort::default()), ["WEB-2", "WEB-10"]);
        let person = TableFilter { person: Some("Alex Kim".into()), ..Default::default() };
        assert_eq!(by(&person, Sort::default()), ["API-3"]);
        let action = TableFilter { action: Some(Action::Remind), ..Default::default() };
        assert_eq!(by(&action, Sort::default()), ["API-3"]);
        let item = Sort { column: Column::Item, descending: false };
        assert_eq!(by(&TableFilter::default(), item), ["API-3", "WEB-2", "WEB-10"]);
    }

    #[test]
    fn should_flip_or_switch_the_sort_on_a_click() {
        let sort = Sort::default();
        assert_eq!(sort, Sort { column: Column::Date, descending: false });
        assert!(sort.clicked(Column::Date).descending);
        assert_eq!(sort.clicked(Column::Notes), Sort { column: Column::Notes, descending: false });
        assert_eq!(Column::ALL.map(Column::title).len(), 9);
        assert_eq!(project_key("WEB-12"), "WEB");
        assert_eq!(project_key("WEB"), "WEB");
    }

    #[test]
    fn should_count_and_guard_notes() {
        assert_eq!(notes_count_text(0), None);
        assert_eq!(notes_count_text(1).as_deref(), Some("· 1 note"));
        assert_eq!(notes_count_text(3).as_deref(), Some("· 3 notes"));
        let note = Note { id: "n".into(), author: "Sam Lee".into(), created_at: 1, body: "Hi".into() };
        assert!(can_delete_note(&note, "Sam Lee", false));
        assert!(can_delete_note(&note, "Ada", true));
        assert!(!can_delete_note(&note, "Ada", false));
    }

    #[test]
    fn should_read_a_reminder_with_and_without_notes() {
        let bare = r#"{"id": "x", "remind_on": "2027-12-01", "person": "Sam", "action": "remind"}"#;
        assert!(serde_json::from_str::<Reminder>(bare).unwrap().notes.is_empty());
        let with = r#"{"id": "x", "remind_on": "2027-12-01", "person": "Sam", "action": "remind",
            "notes": [{"id": "n", "author": "Sam", "created_at": 9, "body": "Hi"}]}"#;
        assert_eq!(serde_json::from_str::<Reminder>(with).unwrap().notes[0].body, "Hi");
    }

    #[test]
    fn should_read_a_reminder_from_the_servers_json() {
        let json = r#"{"id": "x", "task_id": null, "remind_on": "2027-12-01", "person": "Sam Lee",
            "action": "reopen", "created_at": 5, "extra": true}"#;

        let read: Reminder = serde_json::from_str(json).unwrap();

        assert_eq!((read.action, read.task_id, read.repeat_months), (Action::Reopen, None, 0));
    }
}
