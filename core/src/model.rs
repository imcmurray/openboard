use rusqlite::ToSql;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef};
use serde::{Deserialize, Serialize};

use crate::error::CoreError;

/// The category of a lane. A task's status is always the status of the lane it sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Backlog,
    Todo,
    Doing,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    /// Files from before format version 3 call this "normal".
    #[serde(rename = "none", alias = "normal")]
    NoPriority,
    Low,
    Medium,
    High,
    Urgent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub archived: bool,
    pub sort_order: i64,
    pub created_at: i64,
    /// Short uppercase prefix for task ids, like `WEB` in `WEB-12`.
    #[serde(default)]
    pub key: String,
    /// SF Symbol name chosen in the app.
    #[serde(default)]
    pub icon: String,
    /// Color token chosen in the app, like `indigo`.
    #[serde(default)]
    pub color: String,
    /// Up to three `#RRGGBB` colors for the window gradient. Empty uses the project color.
    #[serde(default)]
    pub theme_colors: Vec<String>,
    /// Whether the sidebar follows the system appearance or stays light or dark for this project.
    #[serde(default)]
    pub theme_mode: ThemeMode,
    /// How strongly the theme tints the window, 0 to 100.
    #[serde(default = "default_theme_intensity")]
    pub theme_intensity: i64,
    /// Grain texture over the theme, 0 (none) to 100.
    #[serde(default)]
    pub theme_grain: i64,
}

pub const DEFAULT_THEME_INTENSITY: i64 = 50;
pub const MAX_THEME_COLORS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Auto,
    Light,
    Dark,
}

impl ThemeMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

impl ToSql for ThemeMode {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.as_str().into())
    }
}

impl FromSql for ThemeMode {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        Self::parse(text).ok_or_else(|| FromSqlError::Other(format!("unknown theme mode '{text}'").into()))
    }
}

/// What a sidebar pin points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PinKind {
    Task,
    Cycle,
    Module,
}

/// A task, cycle, or module pinned to the top of its project's sidebar page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub id: String,
    pub project_id: String,
    pub kind: PinKind,
    pub item_id: String,
    pub sort_order: i64,
}

/// What a person is on a project: its lead (at most one) or a member. For organizing only: it
/// grants and hides nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectRole {
    Lead,
    Member,
}

/// A person on a project, by their team name. The lead comes first, then the members in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPerson {
    pub project_id: String,
    pub name: String,
    pub role: ProjectRole,
    pub sort_order: i64,
}

/// Theme colors as stored: `#RRGGBB` in upper case, at most three.
pub(crate) fn normalized_theme_colors(colors: &[String]) -> Result<Vec<String>, CoreError> {
    if colors.len() > MAX_THEME_COLORS {
        return Err(CoreError::invalid(format!("A theme has at most {MAX_THEME_COLORS} colors.")));
    }
    colors
        .iter()
        .map(|color| {
            let color = color.trim().to_ascii_uppercase();
            let valid = color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit());
            if valid { Ok(color) } else { Err(CoreError::invalid(format!("'{color}' is not a #RRGGBB color."))) }
        })
        .collect()
}

fn default_theme_intensity() -> i64 {
    DEFAULT_THEME_INTENSITY
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskKind {
    #[default]
    Task,
    Bug,
    Feature,
    Improvement,
}

/// Where an agent is with a task. `Working` and `Blocked` hold it: no other agent can claim it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentSession {
    #[default]
    #[serde(rename = "")]
    None,
    Working,
    Blocked,
    Idle,
}

/// The longest agent name, in characters.
pub const MAX_AGENT_NAME: usize = 32;

/// A time box for a project, from `start_date` to `end_date` inclusive (both `YYYY-MM-DD`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cycle {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub sort_order: i64,
}

/// A larger piece of work inside a project that groups tasks, like an epic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Module {
    pub id: String,
    pub project_id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskLabel {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub color: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lane {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub status: TaskStatus,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItem {
    pub id: String,
    pub project_id: String,
    /// Empty in files exported before lanes existed; import then picks a lane by status.
    #[serde(default)]
    pub lane_id: String,
    /// Per-project sequence number, shown as `KEY-number`. Never reused.
    #[serde(default)]
    pub number: i64,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    pub status: TaskStatus,
    pub priority: Priority,
    /// Calendar date as `YYYY-MM-DD`, with no time zone.
    #[serde(default)]
    pub due_date: Option<String>,
    pub sort_order: i64,
    pub created_at: i64,
    #[serde(default)]
    pub completed_at: Option<i64>,
    /// Full resolved Git commit object ID, independent of task completion.
    #[serde(default)]
    pub commit_id: Option<String>,
    /// Read-only Git committer timestamp (ISO 8601 with timezone).
    #[serde(default)]
    pub commit_date: Option<String>,
    #[serde(default)]
    pub label_ids: Vec<String>,
    #[serde(default)]
    pub kind: TaskKind,
    #[serde(default)]
    pub cycle_id: Option<String>,
    #[serde(default)]
    pub module_id: Option<String>,
    /// When the task was archived: hidden from the board, lists, and search, and kept until restored.
    #[serde(default)]
    pub archived_at: Option<i64>,
    /// The agent that holds the task or held it last, like `claude`. Empty when no agent took it.
    #[serde(default)]
    pub agent: String,
    /// What that agent is doing with it. Only `claim_task`, `release_task`, and `set_agent_session`
    /// change these two fields.
    #[serde(default)]
    pub agent_session: AgentSession,
    /// The key of the claim that holds the task: one agent session's, so two sessions with the same
    /// name don't share a claim. `claim_task` makes it and hands it to that session only; empty when
    /// nothing holds the task. Never exported: a claim in a file is stale.
    #[serde(default, skip_serializing)]
    pub agent_claim: String,
    /// The person the task is for, by name (`Sam`); empty when nobody is. Only
    /// `ProjectStore::set_task_assignee` changes it, so a save from an app that doesn't know the field
    /// leaves it alone.
    #[serde(default)]
    pub assignee: String,
    /// The first of `devices`, or empty. For clients that know only one device; never read on a save.
    #[serde(default)]
    pub device: String,
    /// The computers the task is about, by host name, in the order added, upper case, no duplicates.
    /// Only `ProjectStore::add_task_devices`, `remove_task_device`, `set_task_device`, and an import
    /// change them.
    #[serde(default)]
    pub devices: Vec<String>,
}

/// The most devices one task can have.
pub const MAX_TASK_DEVICES: usize = 50;

/// The longest device name, in characters.
pub const MAX_DEVICE_NAME: usize = 63;

/// A device name in its stored form: trimmed and upper case, at most `MAX_DEVICE_NAME` letters A to
/// Z, digits, and hyphens. Empty means none.
pub fn normalize_device(value: &str) -> Result<String, CoreError> {
    let name = value.trim();
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(CoreError::invalid("A device name can use only letters (A to Z), digits and hyphens."));
    }
    if name.len() > MAX_DEVICE_NAME {
        return Err(CoreError::invalid(format!("A device name is at most {MAX_DEVICE_NAME} characters.")));
    }
    Ok(name.to_ascii_uppercase())
}

/// The items for one device that people can see on the boards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceTasks {
    /// The device's name as stored.
    pub device: String,
    /// How many of the items are not Done.
    pub open: u32,
    /// How many of the items are Done.
    pub done: u32,
    /// Newest first.
    pub tasks: Vec<TaskItem>,
}

/// When a task arrived in its project (created there, or moved in) and who did it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskArrival {
    pub at: i64,
    pub actor: String,
}

/// When a task was given to the person it's assigned to now, and who gave it to them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAssignment {
    pub at: i64,
    pub actor: String,
    pub assignee: String,
}

/// One change to a task, for its history: which field, from what, to what, and when. Values are the
/// text people see (lane and label names, "High", a date), so the history reads the same after the
/// things it names are renamed or deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskChange {
    pub task_id: String,
    pub at: i64,
    /// `created`, `title`, `notes`, `status`, `type`, `priority`, `due date`, `module`, `labels`, `cycle`,
    /// `device`.
    pub field: String,
    #[serde(default)]
    pub old_value: String,
    #[serde(default)]
    pub new_value: String,
    #[serde(default)]
    pub actor: String,
    /// The entry's number in this store, for Undo. Never exported (a file's entries get new ones).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub seq: i64,
}

fn is_zero(value: &i64) -> bool {
    *value == 0
}

/// How a work item links to another work item (`blocks`, `relates`) or to evidence outside the board
/// (`evidence`: a web address or a file path).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    Blocks,
    Relates,
    Evidence,
}

impl LinkKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Blocks => "blocks",
            Self::Relates => "relates",
            Self::Evidence => "evidence",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "blocks" => Some(Self::Blocks),
            "relates" => Some(Self::Relates),
            "evidence" => Some(Self::Evidence),
            _ => None,
        }
    }
}

impl ToSql for LinkKind {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.as_str().into())
    }
}

impl FromSql for LinkKind {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        Self::parse(text).ok_or_else(|| FromSqlError::Other(format!("unknown link kind '{text}'").into()))
    }
}

/// A link from `source_item` to another work item (`target_item`, for `blocks` and `relates`) or to
/// evidence (`target_ref`). Both items show it; `blocks` reads "blocked by" from the other side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemLink {
    pub id: String,
    pub source_item: String,
    pub kind: LinkKind,
    #[serde(default)]
    pub target_item: Option<String>,
    #[serde(default)]
    pub target_ref: Option<String>,
    pub created_at: i64,
}

/// What a reminder does when its date comes, besides showing on Home.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReminderAction {
    Remind,
    Reopen,
    Copy,
}

impl ReminderAction {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Remind => "remind",
            Self::Reopen => "reopen",
            Self::Copy => "copy",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "remind" => Some(Self::Remind),
            "reopen" => Some(Self::Reopen),
            "copy" => Some(Self::Copy),
            _ => None,
        }
    }
}

impl ToSql for ReminderAction {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.as_str().into())
    }
}

impl FromSql for ReminderAction {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        Self::parse(text).ok_or_else(|| FromSqlError::Other(format!("unknown reminder action '{text}'").into()))
    }
}

/// One reminder on a work item: on `remind_on` the server fires it, and it shows on Home until
/// someone dismisses or snoozes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskReminder {
    pub id: String,
    /// None once the item is deleted.
    #[serde(default)]
    pub task_id: Option<String>,
    /// Snapshot of the item's key, e.g. "WEB-12".
    #[serde(default)]
    pub task_key: String,
    /// Snapshot of the item's title.
    #[serde(default)]
    pub title: String,
    pub remind_on: String,
    pub person: String,
    #[serde(default)]
    pub note: String,
    pub action: ReminderAction,
    /// 0 = no repeat, else 1..=120.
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
    pub created_at: i64,
    #[serde(default)]
    pub last_fired_at: Option<i64>,
    #[serde(default)]
    pub last_fired_on: Option<String>,
    #[serde(default)]
    pub snoozed_from: Option<String>,
    /// The reminder's dated notes, newest first.
    #[serde(default)]
    pub notes: Vec<ReminderNote>,
}

/// One dated line in a reminder's note log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderNote {
    pub id: String,
    pub author: String,
    /// Epoch milliseconds.
    pub created_at: i64,
    pub body: String,
}

/// What one firing did, as `fire_reminders` reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiredReminder {
    pub task_id: Option<String>,
    pub task_key: String,
    pub action: ReminderAction,
    pub new_task_id: Option<String>,
    pub error: Option<String>,
}

/// The actor on every History entry a firing writes.
pub const REMINDER_ACTOR: &str = "Reminder";
/// The longest reminder note, in characters.
pub const MAX_REMINDER_NOTE: usize = 200;
/// The longest line in a reminder's note log, in characters.
pub const MAX_REMINDER_NOTE_BODY: usize = 500;
/// The longest repeat interval, in months.
pub const MAX_REPEAT_MONTHS: u32 = 120;

/// `date` plus `months` calendar months; a day past the end of the month moves to its last day.
pub(crate) fn add_months(date: &str, months: u32) -> Option<String> {
    validate_date(date).ok()?;
    let year: u32 = date[0..4].parse().ok()?;
    let month: u32 = date[5..7].parse().ok()?;
    let day: u32 = date[8..10].parse().ok()?;
    let index = year.checked_mul(12)?.checked_add(month - 1)?.checked_add(months)?;
    let (year, month) = (index / 12, index % 12 + 1);
    if year > 9999 {
        return None;
    }
    let day = day.min(days_in_month(year, month));
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

/// The History text for a reminder: `2027-12-01 for Sam Lee: Renew the cert (create a new item, every 12 months)`.
pub(crate) fn reminder_summary(
    remind_on: &str,
    person: &str,
    note: &str,
    action: ReminderAction,
    repeat_months: u32,
) -> String {
    let mut text = format!("{remind_on} for {person}");
    if !note.is_empty() {
        text.push_str(": ");
        text.push_str(note);
    }
    text.push_str(" (");
    text.push_str(match action {
        ReminderAction::Remind => "just remind",
        ReminderAction::Reopen => "bring the item back",
        ReminderAction::Copy => "create a new item",
    });
    match repeat_months {
        0 => {}
        1 => text.push_str(", every month"),
        n => text.push_str(&format!(", every {n} months")),
    }
    text.push(')');
    text
}

/// Everything a project starts with, from the New Project form in the sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewProject {
    pub name: String,
    /// Empty picks a free key from the name.
    pub key: String,
    /// Empty uses the default icon.
    pub icon: String,
    /// Empty takes the next color in the rotation.
    pub color: String,
    pub theme_colors: Vec<String>,
    pub theme_mode: ThemeMode,
    pub theme_intensity: i64,
    pub theme_grain: i64,
}

impl NewProject {
    pub(crate) fn named(name: String) -> Self {
        NewProject {
            name,
            key: String::new(),
            icon: String::new(),
            color: String::new(),
            theme_colors: Vec::new(),
            theme_mode: ThemeMode::Auto,
            theme_intensity: DEFAULT_THEME_INTENSITY,
            theme_grain: 0,
        }
    }
}

pub(crate) const PROJECT_COLORS: [&str; 8] = ["indigo", "blue", "teal", "green", "orange", "pink", "purple", "red"];
pub(crate) const DEFAULT_PROJECT_ICON: &str = "folder";

/// Initials of a multi-word name, else the first three letters: "Personal Website" -> "PW", "Website" -> "WEB".
pub(crate) fn suggested_key(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let raw: String = match words.as_slice() {
        [] => String::new(),
        [word] => word.chars().take(3).collect(),
        words => words.iter().filter_map(|word| word.chars().next()).collect(),
    };
    let key: String = raw.to_ascii_uppercase().chars().take(5).collect();
    if key.starts_with(|c: char| c.is_ascii_alphabetic()) { key } else { "PRJ".to_string() }
}

pub(crate) fn normalized_key(value: &str) -> Result<String, CoreError> {
    let key = value.trim().to_ascii_uppercase();
    let valid = (1..=5).contains(&key.len())
        && key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.chars().all(|c| c.is_ascii_alphanumeric());
    if valid {
        Ok(key)
    } else {
        Err(CoreError::invalid("A project key is 1 to 5 letters or digits and starts with a letter."))
    }
}

impl TaskStatus {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Todo => "todo",
            Self::Doing => "doing",
            Self::Done => "done",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "backlog" => Some(Self::Backlog),
            "todo" => Some(Self::Todo),
            "doing" => Some(Self::Doing),
            "done" => Some(Self::Done),
            _ => None,
        }
    }
}

impl TaskStatus {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Backlog => "Backlog",
            Self::Todo => "To Do",
            Self::Doing => "In Progress",
            Self::Done => "Done",
        }
    }
}

impl TaskItem {
    /// Moving into Done stamps the completion time; moving out of Done clears it.
    pub(crate) fn with_status(self, status: TaskStatus) -> Self {
        let completed_at = match (self.status, status) {
            (TaskStatus::Done, TaskStatus::Done) => self.completed_at,
            (_, TaskStatus::Done) => Some(crate::db::now_millis()),
            _ => None,
        };
        Self { status, completed_at, ..self }
    }
}

impl Priority {
    /// How the history shows it.
    pub(crate) fn display(self) -> &'static str {
        match self {
            Self::NoPriority => "No priority",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Urgent => "Urgent",
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::NoPriority => "none",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Urgent => "urgent",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "none" => Some(Self::NoPriority),
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "urgent" => Some(Self::Urgent),
            _ => None,
        }
    }
}

impl ToSql for TaskStatus {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.as_str().into())
    }
}

impl FromSql for TaskStatus {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        Self::parse(text).ok_or_else(|| FromSqlError::Other(format!("unknown task status '{text}'").into()))
    }
}

impl ToSql for Priority {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.as_str().into())
    }
}

impl FromSql for Priority {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        Self::parse(text).ok_or_else(|| FromSqlError::Other(format!("unknown priority '{text}'").into()))
    }
}

impl TaskKind {
    pub(crate) fn display(self) -> &'static str {
        match self {
            Self::Task => "Task",
            Self::Bug => "Bug",
            Self::Feature => "Feature",
            Self::Improvement => "Improvement",
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Bug => "bug",
            Self::Feature => "feature",
            Self::Improvement => "improvement",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "task" => Some(Self::Task),
            "bug" => Some(Self::Bug),
            "feature" => Some(Self::Feature),
            "improvement" => Some(Self::Improvement),
            _ => None,
        }
    }
}

impl ToSql for TaskKind {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.as_str().into())
    }
}

impl FromSql for TaskKind {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        Self::parse(text).ok_or_else(|| FromSqlError::Other(format!("unknown task type '{text}'").into()))
    }
}

impl AgentSession {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Working => "working",
            Self::Blocked => "blocked",
            Self::Idle => "idle",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "" => Some(Self::None),
            "working" => Some(Self::Working),
            "blocked" => Some(Self::Blocked),
            "idle" => Some(Self::Idle),
            _ => None,
        }
    }

    /// Whether an agent in this session holds the task.
    pub fn holds(self) -> bool {
        matches!(self, Self::Working | Self::Blocked)
    }
}

impl ToSql for AgentSession {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.as_str().into())
    }
}

impl FromSql for AgentSession {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        Self::parse(text).ok_or_else(|| FromSqlError::Other(format!("unknown agent session '{text}'").into()))
    }
}

/// Most characters a claim key may have.
pub const MAX_CLAIM_KEY: usize = 64;

/// A claim key as given back by an agent: 1 to `MAX_CLAIM_KEY` letters, digits, dots, dashes, or
/// underscores, compared as given.
pub(crate) fn normalize_claim_key(value: &str) -> Result<String, CoreError> {
    let key = value.trim();
    let valid = !key.is_empty()
        && key.chars().count() <= MAX_CLAIM_KEY
        && key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !valid {
        return Err(CoreError::invalid(format!(
            "'{key}' is not a claim key: pass back the claim that claim_task returned."
        )));
    }
    Ok(key.to_string())
}

/// The longest assignee name, in characters.
pub const MAX_ASSIGNEE_NAME: usize = 64;

/// An assignee in its stored form: trimmed, one line, at most `MAX_ASSIGNEE_NAME` characters. Empty
/// means nobody.
pub(crate) fn normalize_assignee(value: &str) -> Result<String, CoreError> {
    let name = value.trim();
    if name.chars().any(char::is_control) {
        return Err(CoreError::invalid("An assignee is a name on one line."));
    }
    if name.chars().count() > MAX_ASSIGNEE_NAME {
        return Err(CoreError::invalid(format!("An assignee's name is at most {MAX_ASSIGNEE_NAME} characters.")));
    }
    Ok(name.to_string())
}

/// An agent name in its stored form: trimmed and lowercase, 1 to `MAX_AGENT_NAME` letters, digits,
/// dots, dashes, or underscores.
pub(crate) fn normalize_agent(value: &str) -> Result<String, CoreError> {
    let name = value.trim().to_lowercase();
    let valid = !name.is_empty()
        && name.chars().count() <= MAX_AGENT_NAME
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !valid {
        return Err(CoreError::invalid(format!(
            "'{}' is not an agent name: use 1 to {MAX_AGENT_NAME} letters, digits, '.', '-', or '_', like claude.",
            value.trim()
        )));
    }
    Ok(name)
}

pub(crate) fn validate_cycle_dates(start: &str, end: &str) -> Result<(), CoreError> {
    validate_date(start)?;
    validate_date(end)?;
    if start > end {
        return Err(CoreError::invalid("A cycle must end on or after the day it starts."));
    }
    Ok(())
}

pub(crate) fn required_text(value: &str, field: &str) -> Result<String, CoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(CoreError::invalid(format!("{field} cannot be empty.")));
    }
    Ok(trimmed.to_string())
}

pub(crate) fn validate_commit_metadata(id: Option<&str>, date: Option<&str>) -> Result<(), CoreError> {
    match (id, date) {
        (None, None) => Ok(()),
        (Some(id), Some(date)) => {
            if ![40, 64].contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(CoreError::invalid("A resolved commit requires its full Git hash."));
            }
            let bytes = date.as_bytes();
            if bytes.len() != 25
                || bytes[10] != b'T'
                || bytes[13] != b':'
                || bytes[16] != b':'
                || !b"+-".contains(&bytes[19])
                || bytes[22] != b':'
                || !date.is_ascii()
            {
                return Err(CoreError::invalid("A commit requires Git's exact ISO 8601 timestamp with timezone."));
            }
            validate_date(&date[..10])?;
            for (start, max) in [(11, 23), (14, 59), (17, 59), (20, 23), (23, 59)] {
                if !date[start..start + 2].bytes().all(|b| b.is_ascii_digit())
                    || date[start..start + 2].parse::<u32>().map_or(true, |n| n > max)
                {
                    return Err(CoreError::invalid("Invalid commit timestamp."));
                }
            }
            Ok(())
        }
        _ => Err(CoreError::invalid("A commit hash and its Git timestamp must be stored together.")),
    }
}

pub(crate) fn validate_date(value: &str) -> Result<(), CoreError> {
    let invalid = || CoreError::invalid(format!("'{value}' is not a date in YYYY-MM-DD form."));
    let bytes = value.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes.iter().enumerate().all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    if !shaped {
        return Err(invalid());
    }
    let year: u32 = value[0..4].parse().map_err(|_| invalid())?;
    let month: u32 = value[5..7].parse().map_err(|_| invalid())?;
    let day: u32 = value[8..10].parse().map_err(|_| invalid())?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return Err(invalid());
    }
    Ok(())
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_real_dates() {
        for date in ["2026-01-31", "2024-02-29", "2000-02-29", "2026-12-01"] {
            assert!(validate_date(date).is_ok(), "{date}");
        }
    }

    #[test]
    fn rejects_malformed_or_impossible_dates() {
        for date in [
            "",
            "2026-1-01",
            "2026/01/01",
            "2026-13-01",
            "2026-00-10",
            "2025-02-29",
            "1900-02-29",
            "2026-04-31",
            "abcd-ef-gh",
        ] {
            assert!(validate_date(date).is_err(), "{date}");
        }
    }

    #[test]
    fn suggests_keys_from_names() {
        assert_eq!(suggested_key("Personal Website"), "PW");
        assert_eq!(suggested_key("website"), "WEB");
        assert_eq!(suggested_key("A b c d e f g"), "ABCDE");
        assert_eq!(suggested_key("Ремонт"), "PRJ");
        assert_eq!(suggested_key("2026 plans"), "PRJ");
    }

    #[test]
    fn validates_keys() {
        assert_eq!(normalized_key(" web2 ").unwrap(), "WEB2");
        for bad in ["", "TOOLONG", "2WEB", "WE-B"] {
            assert!(normalized_key(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn adds_months_with_month_end_clamp() {
        assert_eq!(add_months("2020-01-31", 1).unwrap(), "2020-02-29");
        assert_eq!(add_months("2021-01-31", 1).unwrap(), "2021-02-28");
        assert_eq!(add_months("2020-12-15", 1).unwrap(), "2021-01-15");
        assert_eq!(add_months("2024-02-29", 12).unwrap(), "2025-02-28");
        assert_eq!(add_months("2026-12-17", 24).unwrap(), "2028-12-17");
        assert!(add_months("2020-02-30", 1).is_none());
    }

    #[test]
    fn summarizes_reminders() {
        assert_eq!(
            reminder_summary("2027-12-01", "Sam Lee", "Renew the cert", ReminderAction::Copy, 12),
            "2027-12-01 for Sam Lee: Renew the cert (create a new item, every 12 months)"
        );
        assert_eq!(
            reminder_summary("2027-12-01", "Sam Lee", "", ReminderAction::Remind, 1),
            "2027-12-01 for Sam Lee (just remind, every month)"
        );
        assert_eq!(
            reminder_summary("2027-12-01", "Alex Kim", "", ReminderAction::Reopen, 0),
            "2027-12-01 for Alex Kim (bring the item back)"
        );
    }

    #[test]
    fn normalizes_device_names() {
        assert_eq!(normalize_device("  acme-lt-042 ").unwrap(), "ACME-LT-042");
        assert_eq!(normalize_device("-acme-").unwrap(), "-ACME-");
        assert_eq!(normalize_device("   ").unwrap(), "");
        assert_eq!(normalize_device(&"a".repeat(63)).unwrap(), "A".repeat(63));
        let characters = "A device name can use only letters (A to Z), digits and hyphens.";
        for bad in ["ACME LT", "ACME_LT", "ACME.LT", "ÄCME", "ACME\u{7}LT", &"_".repeat(64)] {
            let error = normalize_device(bad).unwrap_err();
            assert_eq!(error.to_string(), CoreError::invalid(characters).to_string(), "{bad:?}");
        }
        let error = normalize_device(&"a".repeat(64)).unwrap_err();
        assert_eq!(error.to_string(), CoreError::invalid("A device name is at most 63 characters.").to_string());
    }

    #[test]
    fn trims_required_text() {
        assert_eq!(required_text("  Launch  ", "Name").unwrap(), "Launch");
        assert!(required_text("   ", "Name").is_err());
    }
}
