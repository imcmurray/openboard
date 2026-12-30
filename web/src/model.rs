//! 📦 What the server sends, as the web app reads it.
//!
//! A task keeps the exact JSON it arrived as. The store saves a task whole (`update_task`), so an edit
//! starts from that JSON and changes one field: fields this app doesn't show (cycle, agent, archive
//! time, ones added to the core later) go back as they came.

use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Member,
    Admin,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Me {
    pub name: String,
    pub role: Role,
    #[serde(default)]
    pub level: crate::level::Level,
    /// Sent only when the server has device types set.
    #[serde(default)]
    pub device_types: Vec<crate::devices::DeviceType>,
}

/// Someone on the team, as `/api/team` lists them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Teammate {
    pub name: String,
    pub role: Role,
    /// Sent to admins only.
    #[serde(default)]
    pub level: Option<crate::level::Level>,
}

/// What someone is on a project, as `project_people` sends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectRole {
    Lead,
    Member,
}

/// Someone on a project: its lead or a member, by team name. For organizing only.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ProjectPerson {
    pub project_id: String,
    pub name: String,
    pub role: ProjectRole,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub key: String,
    #[serde(default)]
    pub color: String,
    /// SF Symbol name ("hammer", "star.fill"), an emoji, or empty.
    #[serde(default)]
    pub icon: String,
    /// Up to three "#RRGGBB" as the store sends them; may be empty.
    #[serde(default)]
    pub theme_colors: Vec<String>,
    /// "auto", "light" or "dark"; anything else reads as auto.
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    /// 0–100 as stored.
    #[serde(default = "default_theme_intensity")]
    pub theme_intensity: f64,
    /// 0–100 as stored.
    #[serde(default)]
    pub theme_grain: f64,
    /// Every other field as it arrived (notes, archived…), untouched.
    #[serde(flatten)]
    pub other: serde_json::Map<String, Value>,
}

impl Project {
    /// The whole project as the core's `Project` reads it: `other` plus every named field, with the
    /// intensity and grain as the integers the core takes.
    pub fn to_json(&self) -> Value {
        let mut project = self.other.clone();
        let percent = crate::theme::percent;
        for (name, value) in [
            ("id", Value::from(self.id.as_str())),
            ("name", Value::from(self.name.as_str())),
            ("key", Value::from(self.key.as_str())),
            ("color", Value::from(self.color.as_str())),
            ("icon", Value::from(self.icon.as_str())),
            ("theme_colors", Value::from(self.theme_colors.clone())),
            ("theme_mode", Value::from(crate::theme::ThemeMode::from_word(&self.theme_mode).word())),
            ("theme_intensity", Value::from(percent(self.theme_intensity))),
            ("theme_grain", Value::from(percent(self.theme_grain))),
        ] {
            project.insert(name.to_string(), value);
        }
        Value::Object(project)
    }

    /// Arguments for `save_project_settings`. The repository is always null.
    pub fn settings_arguments(
        &self,
        name: &str,
        key: &str,
        description: &str,
        labels: &[Label],
        new_label_name: &str,
        new_label_color: &str,
    ) -> Value {
        let mut project = self.to_json();
        project["name"] = Value::from(name);
        project["key"] = Value::from(key.trim().to_uppercase());
        project["notes"] = Value::from(description);
        let labels: Vec<Value> = labels
            .iter()
            .map(|label| {
                serde_json::json!({
                    "id": label.id, "project_id": self.id, "name": label.name, "color": label.color,
                    "sort_order": label.sort_order,
                })
            })
            .collect();
        serde_json::json!({
            "project": project, "labels": labels, "new_label_name": new_label_name,
            "new_label_color": new_label_color, "repository": null,
        })
    }

    /// Arguments for `update_project`, with only the four theme fields taken from `draft`.
    pub fn theme_arguments(&self, draft: &crate::theme::ThemeDraft) -> Value {
        let mut project = self.to_json();
        project["theme_colors"] = Value::from(draft.colors.iter().take(3).cloned().collect::<Vec<_>>());
        project["theme_mode"] = Value::from(draft.mode.word());
        project["theme_intensity"] = Value::from(draft.intensity.clamp(0, 100));
        project["theme_grain"] = Value::from(draft.grain.clamp(0, 100));
        serde_json::json!({ "project": project })
    }
}

fn default_theme_mode() -> String {
    "auto".to_string()
}

fn default_theme_intensity() -> f64 {
    50.0
}

/// What a sidebar pin points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PinKind {
    Task,
    Cycle,
    Module,
}

impl PinKind {
    pub fn word(self) -> &'static str {
        match self {
            PinKind::Task => "task",
            PinKind::Cycle => "cycle",
            PinKind::Module => "module",
        }
    }
}

/// An item pinned to the top of its project's sidebar, shared by the team.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Pin {
    pub id: String,
    pub project_id: String,
    pub kind: PinKind,
    pub item_id: String,
    pub sort_order: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Backlog,
    Todo,
    Doing,
    Done,
}

impl Status {
    /// The three types a board lane can count as, in menu order.
    pub const BOARD: [Status; 3] = [Status::Todo, Status::Doing, Status::Done];

    /// "Backlog", "To Do", "In Progress", "Done".
    pub fn title(self) -> &'static str {
        match self {
            Status::Backlog => "Backlog",
            Status::Todo => "To Do",
            Status::Doing => "In Progress",
            Status::Done => "Done",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Status::Backlog => "backlog",
            Status::Todo => "todo",
            Status::Doing => "doing",
            Status::Done => "done",
        }
    }

    pub fn css_class(self) -> &'static str {
        match self {
            Status::Backlog => "status-backlog",
            Status::Todo => "status-todo",
            Status::Doing => "status-doing",
            Status::Done => "status-done",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    None,
    Low,
    Medium,
    High,
    Urgent,
}

impl Priority {
    pub const ALL: [Priority; 5] = [Priority::None, Priority::Low, Priority::Medium, Priority::High, Priority::Urgent];

    pub fn word(self) -> &'static str {
        match self {
            Priority::None => "none",
            Priority::Low => "low",
            Priority::Medium => "medium",
            Priority::High => "high",
            Priority::Urgent => "urgent",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Priority::None => "No priority",
            Priority::Low => "Low",
            Priority::Medium => "Medium",
            Priority::High => "High",
            Priority::Urgent => "Urgent",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|priority| priority.word() == word)
    }

    /// Higher is more pressing.
    pub fn rank(self) -> PriorityRank {
        PriorityRank(Self::ALL.iter().position(|priority| *priority == self).expect("ALL lists every priority") as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PriorityRank(u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Task,
    Bug,
    Feature,
    Improvement,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Task, Kind::Bug, Kind::Feature, Kind::Improvement];

    pub fn word(self) -> &'static str {
        match self {
            Kind::Task => "task",
            Kind::Bug => "bug",
            Kind::Feature => "feature",
            Kind::Improvement => "improvement",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Kind::Task => "Task",
            Kind::Bug => "Bug",
            Kind::Feature => "Feature",
            Kind::Improvement => "Improvement",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.word() == word)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Lane {
    pub id: String,
    pub name: String,
    pub status: Status,
    pub sort_order: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Label {
    pub id: String,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub sort_order: i64,
}

impl Label {
    /// The color tokens a label can take.
    pub const COLORS: [&'static str; 10] =
        ["indigo", "blue", "teal", "green", "orange", "pink", "purple", "red", "yellow", "gray"];
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Module {
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub sort_order: i64,
}

impl Module {
    /// Arguments for `update_module`: the new name and description, everything else as it arrived.
    pub fn update_arguments(&self, name: &str, description: &str) -> Value {
        serde_json::json!({ "module": {
            "id": self.id, "project_id": self.project_id, "name": name, "description": description,
            "sort_order": self.sort_order,
        } })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Change {
    pub at: i64,
    pub field: String,
    #[serde(default)]
    pub old_value: String,
    #[serde(default)]
    pub new_value: String,
    #[serde(default)]
    pub actor: String,
    /// The entry's number, for Undo (`revert_change`).
    #[serde(default)]
    pub seq: i64,
}

/// Fields whose History entries `revert_change` can put back.
const UNDOABLE: [&str; 10] =
    ["title", "notes", "type", "priority", "due date", "module", "labels", "status", "assignee", "device"];

/// Which of `changes` (newest first, as `task_history` sends them) get an Undo button: the newest
/// entry of each field that can be undone. An older one would only be refused, since its field has
/// changed again since. Devices come and go one by one, so a device entry has Undo unless a newer
/// one names the same device.
pub fn undoable(changes: &[Change]) -> Vec<bool> {
    let mut seen = std::collections::HashSet::new();
    let mut devices = std::collections::HashSet::new();
    changes
        .iter()
        .map(|change| {
            if change.field == "device" {
                let mut newest = true;
                for name in [&change.old_value, &change.new_value].into_iter().filter(|name| !name.is_empty()) {
                    newest &= devices.insert(name.as_str());
                }
                newest && change.seq > 0
            } else {
                UNDOABLE.contains(&change.field.as_str()) && change.seq > 0 && seen.insert(change.field.as_str())
            }
        })
        .collect()
}

impl Change {
    /// "Status: To Do → In Progress", or "Created" for the first entry.
    pub fn describe(&self) -> String {
        let field = capitalized(&self.field);
        match (self.old_value.is_empty(), self.new_value.is_empty()) {
            _ if self.field == "created" => field,
            _ if self.field == "notes" => "Notes edited".to_string(),
            _ if self.field == "checked" => format!("Checked: {}", self.new_value),
            _ if self.field == "unchecked" => format!("Unchecked: {}", self.new_value),
            _ if self.field == "links" && self.old_value.is_empty() => format!("Linked: {}", self.new_value),
            _ if self.field == "links" => format!("Unlinked: {}", self.old_value),
            _ if self.field == "reminder" && self.new_value.starts_with("note added: ") => {
                format!("Reminder note added: {}", &self.new_value["note added: ".len()..])
            }
            _ if self.field == "reminder" && self.new_value.starts_with("note removed: ") => {
                format!("Reminder note removed: {}", &self.new_value["note removed: ".len()..])
            }
            _ if self.field == "reminder" && self.new_value.is_empty() => "Reminder cleared".to_string(),
            _ if self.field == "reminder" => format!("Reminder: {}", self.new_value),
            _ if self.field == "reminder fired" => format!("Reminder fired: {}", self.new_value),
            _ if self.field == "reminder dismissed" => "Reminder dismissed".to_string(),
            _ if self.field == "reminder snoozed" => format!("Reminder snoozed until {}", self.new_value),
            (true, true) => field,
            (true, false) => format!("{field}: {}", self.new_value),
            (false, true) => format!("{field}: {} → none", self.old_value),
            (false, false) => format!("{field}: {} → {}", self.old_value, self.new_value),
        }
    }

    /// Who made the change: a name, or "the app" for edits from a desktop app, which record none.
    pub fn who(&self) -> &str {
        if self.actor.is_empty() { "the app" } else { &self.actor }
    }
}

fn capitalized(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

/// The fields the web app reads. The rest of the task stays in [`Task::raw`].
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TaskData {
    pub id: String,
    pub project_id: String,
    pub lane_id: String,
    pub number: i64,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    pub status: Status,
    pub priority: Priority,
    #[serde(default)]
    pub due_date: Option<String>,
    pub sort_order: i64,
    pub created_at: i64,
    #[serde(default)]
    pub completed_at: Option<i64>,
    #[serde(default)]
    pub archived_at: Option<i64>,
    #[serde(default)]
    pub label_ids: Vec<String>,
    pub kind: Kind,
    #[serde(default)]
    pub module_id: Option<String>,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub agent_session: String,
    #[serde(default)]
    pub assignee: String,
    /// The first of `devices`, or empty.
    #[serde(default)]
    pub device: String,
    #[serde(default)]
    pub devices: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "Value")]
pub struct Task {
    pub data: TaskData,
    raw: Value,
}

impl TryFrom<Value> for Task {
    type Error = serde_json::Error;

    fn try_from(raw: Value) -> Result<Self, Self::Error> {
        let mut data = TaskData::deserialize(&raw)?;
        // A task with only the single field has that one device.
        if data.devices.is_empty() && !data.device.is_empty() {
            data.devices.push(data.device.clone());
        }
        Ok(Self { data, raw })
    }
}

/// One change to a task's own fields. Lane, order, and labels have their own store calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Title(String),
    Notes(String),
    Priority(Priority),
    Kind(Kind),
    Due(Option<String>),
    Module(Option<String>),
}

impl Edit {
    /// The field of the task's JSON this changes, and its new value.
    fn field(&self) -> (&'static str, Value) {
        match self {
            Edit::Title(title) => ("title", Value::from(title.as_str())),
            Edit::Notes(notes) => ("notes", Value::from(notes.as_str())),
            Edit::Priority(priority) => ("priority", Value::from(priority.word())),
            Edit::Kind(kind) => ("kind", Value::from(kind.word())),
            Edit::Due(due) => ("due_date", due.as_deref().map_or(Value::Null, Value::from)),
            Edit::Module(module) => ("module_id", module.as_deref().map_or(Value::Null, Value::from)),
        }
    }
}

impl Task {
    /// `HELP-12`.
    pub fn display_id(&self, project_key: &str) -> String {
        format!("{project_key}-{}", self.data.number)
    }

    /// The task placed in another lane and position, as the server will have it after `move_task`.
    pub fn moved(&self, lane_id: &str, status: Status, sort_order: i64) -> Task {
        let mut raw = self.raw.clone();
        raw["lane_id"] = Value::from(lane_id);
        raw["status"] = Value::from(status.word());
        raw["sort_order"] = Value::from(sort_order);
        Task { data: TaskData { lane_id: lane_id.to_string(), status, sort_order, ..self.data.clone() }, raw }
    }

    /// The task with another assignee, as the server will have it after `set_task_assignee`.
    pub fn assigned(&self, assignee: &str) -> Task {
        let mut raw = self.raw.clone();
        raw["assignee"] = Value::from(assignee);
        Task { data: TaskData { assignee: assignee.to_string(), ..self.data.clone() }, raw }
    }

    /// The task in another module (None = no module), as the server will have it after the update.
    pub fn with_module(&self, module_id: Option<&str>) -> Task {
        let mut raw = self.raw.clone();
        raw["module_id"] = module_id.map_or(Value::Null, Value::from);
        Task { data: TaskData { module_id: module_id.map(str::to_string), ..self.data.clone() }, raw }
    }

    /// The task with another priority.
    pub fn with_priority(&self, priority: Priority) -> Task {
        let mut raw = self.raw.clone();
        raw["priority"] = Value::from(priority.word());
        Task { data: TaskData { priority, ..self.data.clone() }, raw }
    }

    /// Arguments for `update_task`: the task as it arrived with one field changed.
    ///
    /// The commit fields are left out, which tells the store to keep the linked commit: sent back, a
    /// linked commit would be looked up again in a Git repository the server may not have.
    pub fn update_arguments(&self, edit: &Edit) -> Value {
        let mut task = self.raw.clone();
        let fields = task.as_object_mut().expect("A task arrives as a JSON object.");
        let (name, value) = edit.field();
        fields.insert(name.to_string(), value);
        fields.remove("commit_id");
        fields.remove("commit_date");
        serde_json::json!({ "task": task })
    }

    /// Arguments for `update_task_from`: the task as it arrived, and the same with every edit applied.
    /// The commit fields are the same in both, so the store keeps the linked commit.
    pub fn edited_arguments(&self, edits: &[Edit]) -> Value {
        let mut task = self.raw.clone();
        let fields = task.as_object_mut().expect("A task arrives as a JSON object.");
        for edit in edits {
            let (name, value) = edit.field();
            fields.insert(name.to_string(), value);
        }
        serde_json::json!({ "base": self.raw, "task": task })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub(crate) fn task_json(id: &str, lane_id: &str, number: i64, sort_order: i64) -> Value {
        json!({
            "id": id, "project_id": "p1", "lane_id": lane_id, "number": number, "title": format!("Task {number}"),
            "notes": "", "status": "todo", "priority": "none", "due_date": null, "sort_order": sort_order,
            "created_at": 1_700_000_000_000_i64, "completed_at": null, "commit_id": "abc1234",
            "commit_date": "2026-01-01T00:00:00+00:00", "label_ids": [], "kind": "task", "cycle_id": "c1",
            "module_id": null, "archived_at": null, "agent": "", "agent_session": "", "a_field_added_later": 7
        })
    }

    pub(crate) fn task(id: &str, lane_id: &str, number: i64, sort_order: i64) -> Task {
        serde_json::from_value(task_json(id, lane_id, number, sort_order)).unwrap()
    }

    /// A task with some fields replaced, like `{"status": "doing", "assignee": "Sam"}`.
    pub(crate) fn task_with(id: &str, number: i64, fields: Value) -> Task {
        let mut json = task_json(id, "l1", number, number);
        for (name, value) in fields.as_object().unwrap() {
            json[name] = value.clone();
        }
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn should_put_a_task_in_another_module_in_data_and_raw() {
        let moved = task("a", "l", 1, 1).with_module(Some("m2"));

        assert_eq!(moved.data.module_id.as_deref(), Some("m2"));
        assert_eq!(moved.raw["module_id"], json!("m2"));
        assert_eq!(moved.raw["a_field_added_later"], json!(7));
        let cleared = moved.with_module(None);
        assert_eq!(cleared.data.module_id, None);
        assert_eq!(cleared.raw["module_id"], Value::Null);
    }

    #[test]
    fn should_give_a_task_another_priority_in_data_and_raw() {
        let raised = task("a", "l", 1, 1).with_priority(Priority::High);

        assert_eq!(raised.data.priority, Priority::High);
        assert_eq!(raised.update_arguments(&Edit::Title("T".into()))["task"]["priority"], json!("high"));
        assert_eq!(raised.raw["a_field_added_later"], json!(7));
    }

    #[test]
    fn should_read_a_projects_icon_and_keep_the_fields_it_does_not_read() {
        let project: Project = serde_json::from_value(json!({
            "id": "p1", "name": "Website", "key": "WEB", "color": "teal", "icon": "globe",
            "theme_colors": ["#6E5BF0", "#C45BD8"], "theme_mode": "auto", "theme_intensity": 60,
            "theme_grain": 20, "archived": false, "notes": "", "a_field_added_later": 7
        }))
        .unwrap();

        assert_eq!((project.icon.as_str(), project.color.as_str()), ("globe", "teal"));
        assert_eq!(project.theme_colors, ["#6E5BF0", "#C45BD8"]);
        assert_eq!((project.theme_mode.as_str(), project.theme_intensity, project.theme_grain), ("auto", 60.0, 20.0));
        let kept: Vec<&str> = project.other.keys().map(String::as_str).collect();
        assert_eq!(kept.len(), 3);
        assert!(["archived", "notes", "a_field_added_later"].iter().all(|field| kept.contains(field)));
    }

    const SAMPLES: &str = include_str!("../../samples/sample-data.json");

    /// A project of the sample data, by key.
    pub(crate) fn sample(key: &str) -> Project {
        let data: Value = serde_json::from_str(SAMPLES).expect("the sample data is JSON");
        let projects = data["projects"].as_array().expect("the samples list projects");
        let found = projects.iter().find(|project| project["key"] == key).expect("a sample project");
        serde_json::from_value(found.clone()).expect("a project as the core writes it")
    }

    fn project_with(fields: Value) -> Project {
        let mut project = json!({ "id": "p1", "name": "Project", "key": "P" });
        for (name, value) in fields.as_object().expect("fields are an object") {
            project[name] = value.clone();
        }
        serde_json::from_value(project).expect("a project")
    }

    #[test]
    fn should_read_the_theme_fields_of_the_ob_sample_and_keep_the_others() {
        let ob = sample("OB");

        assert_eq!(ob.theme_colors, ["#6E5BF0", "#C45BD8"]);
        assert_eq!(ob.theme_mode, "auto");
        assert_eq!(ob.theme_intensity, 60.0);
        assert_eq!(ob.theme_grain, 20.0);
        assert!(ob.other.contains_key("archived"));
        assert!(ob.other.contains_key("notes"));
        for field in ["theme_colors", "theme_mode", "theme_intensity", "theme_grain"] {
            assert!(!ob.other.contains_key(field), "{field} is still in `other`");
        }
    }

    #[test]
    fn should_save_settings_with_the_key_uppercased_and_no_repository() {
        let ob = sample("OB");

        let arguments = ob.settings_arguments("Name", " qa ", "About", &[], "", "blue");

        assert_eq!(arguments["project"]["key"], json!("QA"));
        assert_eq!(arguments["project"]["notes"], json!("About"));
        assert_eq!(arguments["project"]["theme_intensity"], json!(60));
        assert_eq!(arguments["project"]["sort_order"], ob.other["sort_order"]);
        assert_eq!(arguments["repository"], Value::Null);
    }

    /// A project with every field the core's `Project` has, and one added later.
    fn whole_project() -> Value {
        json!({
            "id": "p1", "name": "Website", "key": "WEB", "color": "teal", "icon": "globe", "notes": "Old",
            "archived": false, "sort_order": 2, "created_at": 1_700_000_000_000_i64,
            "theme_colors": ["#6E5BF0"], "theme_mode": "dark", "theme_intensity": 60, "theme_grain": 20,
            "a_field_added_later": 7
        })
    }

    fn read_project(json: Value) -> Project {
        serde_json::from_value(json).expect("a project")
    }

    #[test]
    fn should_write_the_whole_project_with_whole_numbers() {
        // The core's intensity and grain arrive as 60 and 20, are read as floats, and go back whole.
        assert_eq!(read_project(whole_project()).to_json(), whole_project());

        for (stored, sent) in [(60.0, 60), (12.6, 13), (-5.0, 0), (140.0, 100)] {
            let mut project = read_project(whole_project());
            project.theme_intensity = stored;
            project.theme_grain = stored;
            let written = project.to_json();

            assert_eq!(written["theme_intensity"], json!(sent), "{stored}");
            assert_eq!(written["theme_grain"], json!(sent), "{stored}");
        }
    }

    #[test]
    fn should_send_exactly_the_settings_arguments() {
        let label: Label = serde_json::from_value(json!({
            "id": "l1", "name": "Docs", "color": "red", "project_id": "other", "sort_order": 3
        }))
        .unwrap();

        let arguments = read_project(whole_project()).settings_arguments("Site", "st", "New", &[label], "QA", "pink");

        let mut project = whole_project();
        project["name"] = json!("Site");
        project["key"] = json!("ST");
        project["notes"] = json!("New");
        assert_eq!(
            arguments,
            json!({
                "project": project,
                "labels": [{ "id": "l1", "project_id": "p1", "name": "Docs", "color": "red", "sort_order": 3 }],
                "new_label_name": "QA",
                "new_label_color": "pink",
                "repository": null
            })
        );
    }

    #[test]
    fn should_change_only_the_theme_in_the_theme_arguments() {
        let draft = crate::theme::ThemeDraft {
            colors: ["#111111", "#222222", "#333333", "#444444"].map(String::from).to_vec(),
            mode: crate::theme::ThemeMode::Light,
            intensity: 140,
            grain: -3,
        };

        let arguments = read_project(whole_project()).theme_arguments(&draft);

        let mut project = whole_project();
        project["theme_colors"] = json!(["#111111", "#222222", "#333333"]);
        project["theme_mode"] = json!("light");
        project["theme_intensity"] = json!(100);
        project["theme_grain"] = json!(0);
        assert_eq!(arguments, json!({ "project": project }));
    }

    #[test]
    fn should_default_the_theme_fields_that_are_missing() {
        let plain = project_with(json!({}));

        assert!(plain.theme_colors.is_empty());
        assert_eq!(plain.theme_mode, "auto");
        assert_eq!(plain.theme_intensity, 50.0);
        assert_eq!(plain.theme_grain, 0.0);
    }

    #[test]
    fn should_read_a_float_intensity_and_grain() {
        let floats = project_with(json!({ "theme_intensity": 0.5, "theme_grain": 12.5 }));

        assert_eq!(floats.theme_intensity, 0.5);
        assert_eq!(floats.theme_grain, 12.5);
    }

    #[test]
    fn should_default_a_projects_icon_and_color_to_empty() {
        let project: Project = serde_json::from_value(json!({ "id": "p1", "name": "Website", "key": "WEB" })).unwrap();

        assert_eq!((project.icon.as_str(), project.color.as_str()), ("", ""));
    }

    #[test]
    fn should_read_pins_as_the_core_writes_them() {
        let sent = json!({ "id": "pin-1", "project_id": "p", "kind": "module", "item_id": "m", "sort_order": 1 });

        let pin: Pin = serde_json::from_value(sent).unwrap();

        assert_eq!((pin.kind, pin.item_id.as_str(), pin.sort_order), (PinKind::Module, "m", 1));
        for kind in [PinKind::Task, PinKind::Cycle, PinKind::Module] {
            assert_eq!(serde_json::from_value::<PinKind>(json!(kind.word())).unwrap(), kind);
        }
    }

    #[test]
    fn should_title_each_status() {
        assert_eq!(Status::Backlog.title(), "Backlog");
        assert_eq!(Status::Todo.title(), "To Do");
        assert_eq!(Status::Doing.title(), "In Progress");
        assert_eq!(Status::Done.title(), "Done");
    }

    #[test]
    fn should_offer_the_board_statuses_in_menu_order() {
        assert_eq!(Status::BOARD, [Status::Todo, Status::Doing, Status::Done]);
    }

    #[test]
    fn should_read_the_fields_the_app_shows() {
        let task = task("t1", "l1", 12, 3);

        assert_eq!(task.data.title, "Task 12");
        assert_eq!(task.data.status, Status::Todo);
        assert_eq!(task.data.priority, Priority::None);
        assert_eq!(task.display_id("HELP"), "HELP-12");
    }

    #[test]
    fn should_send_back_every_field_it_does_not_show_when_editing() {
        let task = task("t1", "l1", 12, 3);

        let arguments = task.update_arguments(&Edit::Title("Reset printer".into()));

        let mut expected = task_json("t1", "l1", 12, 3);
        expected["title"] = json!("Reset printer");
        let fields = expected.as_object_mut().unwrap();
        fields.remove("commit_id");
        fields.remove("commit_date");
        assert_eq!(arguments, json!({ "task": expected }));
    }

    #[test]
    fn should_place_a_task_in_another_lane_in_its_fields_and_its_json() {
        let task = task("t1", "l1", 12, 3);

        let moved = task.moved("l2", Status::Doing, 0);

        assert_eq!((moved.data.lane_id.as_str(), moved.data.status, moved.data.sort_order), ("l2", Status::Doing, 0));
        let arguments = moved.update_arguments(&Edit::Title("Same".into()));
        assert_eq!(
            (&arguments["task"]["lane_id"], &arguments["task"]["status"], &arguments["task"]["sort_order"]),
            (&json!("l2"), &json!("doing"), &json!(0))
        );
    }

    #[test]
    fn should_leave_the_commit_out_so_the_store_keeps_it() {
        let task = task("t1", "l1", 12, 3);

        let arguments = task.update_arguments(&Edit::Priority(Priority::High));

        assert_eq!(arguments["task"].get("commit_id"), None);
        assert_eq!(arguments["task"].get("commit_date"), None);
        assert_eq!(arguments["task"]["priority"], json!("high"));
    }

    #[test]
    fn should_clear_a_due_date_and_module_with_null() {
        let task = task("t1", "l1", 12, 3);

        assert_eq!(task.update_arguments(&Edit::Due(None))["task"]["due_date"], Value::Null);
        assert_eq!(task.update_arguments(&Edit::Module(None))["task"]["module_id"], Value::Null);
        assert_eq!(
            task.update_arguments(&Edit::Due(Some("2026-12-24".into())))["task"]["due_date"],
            json!("2026-12-24")
        );
    }

    #[test]
    fn should_write_priority_and_kind_as_the_store_reads_them() {
        for priority in Priority::ALL {
            assert_eq!(serde_json::from_value::<Priority>(json!(priority.word())).unwrap(), priority);
            assert_eq!(Priority::from_word(priority.word()), Some(priority));
        }
        for kind in Kind::ALL {
            assert_eq!(serde_json::from_value::<Kind>(json!(kind.word())).unwrap(), kind);
            assert_eq!(Kind::from_word(kind.word()), Some(kind));
        }
        assert_eq!(Priority::from_word("normal"), None);
    }

    fn change(field: &str, old_value: &str, new_value: &str, actor: &str) -> Change {
        Change {
            at: 0,
            field: field.into(),
            old_value: old_value.into(),
            new_value: new_value.into(),
            actor: actor.into(),
            seq: 0,
        }
    }

    #[test]
    fn should_offer_undo_on_the_newest_entry_of_each_undoable_field() {
        let numbered = |field: &str, seq: i64| Change { seq, ..change(field, "", "", "") };
        let history = [
            numbered("title", 5),
            numbered("status", 4),
            numbered("title", 3),
            numbered("created", 1),
            numbered("notes", 0),
        ];

        assert_eq!(undoable(&history), [true, true, false, false, false]);
    }

    #[test]
    fn should_describe_link_entries() {
        assert_eq!(change("links", "", "blocked by WEB-1", "Sam").describe(), "Linked: blocked by WEB-1");
        assert_eq!(
            change("links", "evidence https://example.com", "", "Sam").describe(),
            "Unlinked: evidence https://example.com"
        );
    }

    #[test]
    fn should_describe_reminder_entries_and_never_offer_undo_for_them() {
        let set = "2027-12-01 for Sam Lee (just remind)";
        assert_eq!(change("reminder", "", set, "Sam").describe(), format!("Reminder: {set}"));
        assert_eq!(change("reminder", set, "", "Sam").describe(), "Reminder cleared");
        assert_eq!(
            change("reminder fired", "", "Created WEB-13", "Reminder").describe(),
            "Reminder fired: Created WEB-13"
        );
        assert_eq!(change("reminder dismissed", "", "", "Sam").describe(), "Reminder dismissed");
        assert_eq!(change("reminder snoozed", "", "2027-12-08", "Sam").describe(), "Reminder snoozed until 2027-12-08");
        let history: Vec<Change> = ["reminder", "reminder fired", "reminder dismissed", "reminder snoozed"]
            .into_iter()
            .map(|field| Change { seq: 1, ..change(field, "", "x", "Sam") })
            .collect();
        assert_eq!(undoable(&history), [false; 4]);
    }

    #[test]
    fn should_describe_reminder_note_entries() {
        let added = change("reminder", "", "note added: Called the vendor", "Sam");
        let removed = change("reminder", "", "note removed: Called the vendor", "Sam");
        assert_eq!(added.describe(), "Reminder note added: Called the vendor");
        assert_eq!(removed.describe(), "Reminder note removed: Called the vendor");
    }

    #[test]
    fn should_describe_history_entries() {
        assert_eq!(change("created", "", "", "Sam").describe(), "Created");
        assert_eq!(change("status", "To Do", "In Progress", "Sam").describe(), "Status: To Do → In Progress");
        assert_eq!(change("due date", "", "2026-12-24", "Sam").describe(), "Due date: 2026-12-24");
        assert_eq!(change("module", "Launch", "", "Sam").describe(), "Module: Launch → none");
        assert_eq!(change("notes", "old text", "new text", "Sam").describe(), "Notes edited");
        assert_eq!(change("checked", "", "Backup", "Sam").describe(), "Checked: Backup");
        assert_eq!(change("unchecked", "", "Backup", "Sam").describe(), "Unchecked: Backup");
    }

    #[test]
    fn should_describe_device_entries_and_offer_undo_for_the_newest() {
        let text = |old: &str, new: &str| change("device", old, new, "Sam").describe();
        assert_eq!(text("", "ACME-LT-042"), "Device: ACME-LT-042");
        assert_eq!(text("ACME-LT-042", "ACME-PC-007"), "Device: ACME-LT-042 → ACME-PC-007");
        assert_eq!(text("ACME-LT-042", ""), "Device: ACME-LT-042 → none");
        let history = [2, 1].map(|seq| Change { seq, ..change("device", "", "ACME-LT-042", "Sam") });
        assert_eq!(undoable(&history), [true, false]);
    }

    #[test]
    fn should_name_the_app_when_a_change_has_no_actor() {
        assert_eq!(change("title", "a", "b", "").who(), "the app");
        assert_eq!(change("title", "a", "b", "Sam").who(), "Sam");
    }
}
