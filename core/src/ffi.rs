//! The store as JSON calls: a method name and its arguments in, `{"ok": <value>}` or
//! `{"error": {"kind": "...", "message": "..."}}` out. The team server answers every
//! `/api/call/<method>` with [`call`]. Every model already serializes with serde, so a new store
//! method needs one line in [`dispatch`] and a test here.
//!
//! Kinds are `storage`, `not_found`, `invalid_input`, `import` (the [`CoreError`] cases), and
//! `bad_call` for a method or argument this doesn't know.

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::error::CoreError;
use crate::model::{
    AgentSession, Cycle, Module, NewProject, PinKind, Project, ReminderAction, TaskItem, TaskLabel, TaskStatus,
};
use crate::store::ProjectStore;
use crate::transfer::ImportMode;

/// Runs `method` on `store` with `arguments`.
pub fn call(store: &Arc<ProjectStore>, method: &str, arguments: &Value) -> Value {
    match dispatch(store, method, arguments) {
        Ok(Ok(value)) => json!({ "ok": value }),
        Ok(Err(error)) => {
            let kind = match &error {
                CoreError::Storage { .. } => "storage",
                CoreError::NotFound { .. } => "not_found",
                CoreError::InvalidInput { .. } => "invalid_input",
                CoreError::Import { .. } => "import",
            };
            json!({ "error": { "kind": kind, "message": error.to_string() } })
        }
        Err(message) => bad_call(&message),
    }
}

/// The outer `Result` is a bad call (unknown method, missing or malformed argument); the inner one is
/// the store's own answer.
fn dispatch(store: &ProjectStore, method: &str, args: &Value) -> Result<Result<Value, CoreError>, String> {
    let a = Args(args);
    Ok(match method {
        "projects" => to_json(store.projects(a.get("include_archived")?)),
        "create_project" => to_json(store.create_project(a.get("name")?)),
        "create_project_from" => to_json(store.create_project_from(a.get::<NewProject>("draft")?)),
        "suggest_project_key" => to_json(store.suggest_project_key(a.get("name")?)),
        "rename_project" => to_json(store.rename_project(a.get("id")?, a.get("name")?)),
        "update_project" => to_json(store.update_project(a.get::<Project>("project")?)),
        "save_project_settings" => to_json(store.save_project_settings(
            a.get::<Project>("project")?,
            a.get::<Vec<TaskLabel>>("labels")?,
            a.get("new_label_name")?,
            a.get("new_label_color")?,
            a.get("repository")?,
        )),
        "move_project" => to_json(store.move_project(a.get("id")?, a.get("index")?)),
        "set_project_archived" => to_json(store.set_project_archived(a.get("id")?, a.get("archived")?)),
        "delete_project" => to_json(store.delete_project(a.get("id")?)),

        "labels" => to_json(store.labels(a.get("project_id")?)),
        "create_label" => to_json(store.create_label(a.get("project_id")?, a.get("name")?, a.get("color")?)),
        "update_label" => to_json(store.update_label(a.get::<TaskLabel>("label")?)),
        "delete_label" => to_json(store.delete_label(a.get("id")?)),
        "set_task_labels" => to_json(store.set_task_labels(a.get("task_id")?, a.get("label_ids")?)),

        "lanes" => to_json(store.lanes(a.get("project_id")?)),
        "create_lane" => {
            to_json(store.create_lane(a.get("project_id")?, a.get("name")?, a.get::<TaskStatus>("status")?))
        }
        "rename_lane" => to_json(store.rename_lane(a.get("id")?, a.get("name")?)),
        "set_lane_status" => to_json(store.set_lane_status(a.get("id")?, a.get::<TaskStatus>("status")?)),
        "move_lane" => to_json(store.move_lane(a.get("id")?, a.get("index")?)),
        "delete_lane" => to_json(store.delete_lane(a.get("id")?, a.get("move_tasks_to")?)),

        "tasks" => to_json(store.tasks(a.get("project_id")?)),
        "team_tasks" => to_json(store.team_tasks(a.get("done_since")?)),
        "create_task" => to_json(store.create_task(a.get("lane_id")?, a.get("title")?, a.get("at_top")?)),
        "update_task" => {
            // Older clients (including the Windows UI) do not serialize commit fields.
            // Omission preserves the stored reference; explicit null still unlinks it.
            let update_commit = args.get("task").and_then(|task| task.get("commit_id")).is_some();
            to_json(store.update_task_fields(a.get::<TaskItem>("task")?, update_commit))
        }
        "update_task_from" => to_json(store.update_task_from(a.get::<TaskItem>("base")?, a.get::<TaskItem>("task")?)),
        "move_task" => to_json(store.move_task(a.get("id")?, a.get("lane_id")?, a.get("index")?)),
        "set_task_status" => to_json(store.set_task_status(a.get("id")?, a.get::<TaskStatus>("status")?)),
        "delete_task" => to_json(store.delete_task(a.get("id")?)),
        "archive_task" => to_json(store.archive_task(a.get("id")?)),
        "restore_task" => to_json(store.restore_task(a.get("id")?)),
        "claim_task" => to_json(store.claim_task(
            a.get("id")?,
            a.get("agent")?,
            a.optional("claim")?,
            a.optional("force")?.unwrap_or(false),
        )),
        "release_task" => to_json(store.release_task(a.get("id")?, a.optional("agent")?, a.optional("claim")?)),
        "set_agent_session" => to_json(store.set_agent_session(
            a.get("id")?,
            a.get::<AgentSession>("session")?,
            a.optional("agent")?,
            a.optional("claim")?,
        )),
        "archived_tasks" => to_json(store.archived_tasks(a.get("project_id")?)),
        "task_history" => to_json(store.task_history(a.get("task_id")?)),
        "task_arrivals" => to_json(store.task_arrivals(a.get("project_id")?, a.get("since")?)),
        "item_links" => to_json(store.item_links(a.get("task_id")?)),
        "create_item_link" => to_json(store.create_item_link(
            a.get("source_item")?,
            a.get("kind")?,
            a.optional("target_item")?,
            a.optional("target_ref")?,
        )),
        "delete_item_link" => to_json(store.delete_item_link(a.get("id")?)),
        "set_reminder" => to_json(store.set_reminder(
            a.get("task_id")?,
            a.get("remind_on")?,
            a.get("person")?,
            a.get("note")?,
            a.get::<ReminderAction>("action")?,
            a.get("repeat_months")?,
        )),
        "clear_reminder" => to_json(store.clear_reminder(a.get("task_id")?)),
        "add_reminder_note" => to_json(store.add_reminder_note(a.get("task_id")?, a.get("body")?)),
        "delete_reminder_note" => {
            to_json(store.delete_reminder_note(a.get("id")?, a.optional("any_author")?.unwrap_or(false)))
        }
        "reminders" => to_json(store.reminders()),
        "fire_reminders" => to_json(store.fire_reminders(a.get("today")?, a.get("dry_run")?)),
        "dismiss_reminder" => to_json(store.dismiss_reminder(a.get("task_id")?)),
        "snooze_reminder" => to_json(store.snooze_reminder(a.get("task_id")?, a.get("until")?)),
        "blocked_task_ids" => to_json(store.blocked_task_ids(a.get("project_id")?)),
        "revert_change" => to_json(store.revert_change(a.get("task_id")?, a.get("seq")?)),
        "task_assignments" => to_json(store.task_assignments(a.get("project_id")?, a.get("since")?)),
        "task_activity" => to_json(store.task_activity(a.get("project_id")?)),
        "move_task_to_project" => to_json(store.move_task_to_project(a.get("id")?, a.get("project_id")?)),
        "set_checklist_item" => {
            to_json(store.set_checklist_item(a.get("id")?, a.get("line")?, a.get("expected")?, a.get("checked")?))
        }
        "set_task_assignee" => to_json(store.set_task_assignee(a.get("id")?, a.get("assignee")?)),
        "set_task_device" => to_json(store.set_task_device(a.get("id")?, a.get("device")?)),
        "add_task_devices" => to_json(store.add_task_devices(a.get("id")?, a.get("devices")?)),
        "remove_task_device" => to_json(store.remove_task_device(a.get("id")?, a.get("device")?)),
        "device_tasks" => to_json(store.device_tasks(a.get("device")?, a.optional("except")?)),
        "device_names" => to_json(store.device_names()),

        "search" => to_json(store.search(a.get("query")?, a.get("limit")?)),
        "search_tasks" => to_json(store.search_tasks(a.get("query")?, a.get("limit")?)),

        "cycles" => to_json(store.cycles(a.get("project_id")?)),
        "create_cycle" => {
            to_json(store.create_cycle(a.get("project_id")?, a.get("name")?, a.get("start_date")?, a.get("end_date")?))
        }
        "update_cycle" => to_json(store.update_cycle(a.get::<Cycle>("cycle")?)),
        "delete_cycle" => to_json(store.delete_cycle(a.get("id")?)),

        "modules" => to_json(store.modules(a.get("project_id")?)),
        "create_module" => to_json(store.create_module(a.get("project_id")?, a.get("name")?, a.get("description")?)),
        "update_module" => to_json(store.update_module(a.get::<Module>("module")?)),
        "delete_module" => to_json(store.delete_module(a.get("id")?)),

        "project_people" => to_json(store.project_people()),
        "rename_person" => to_json(store.rename_person(a.get("name")?, a.get("new_name")?)),
        "set_project_people" => {
            to_json(store.set_project_people(a.get("project_id")?, a.get("lead")?, a.get("members")?))
        }
        "pins" => to_json(store.pins(a.get("project_id")?)),
        "pin_item" => to_json(store.pin_item(a.get::<PinKind>("kind")?, a.get("item_id")?)),
        "unpin_item" => to_json(store.unpin_item(a.get::<PinKind>("kind")?, a.get("item_id")?)),
        "move_pin" => to_json(store.move_pin(a.get("id")?, a.get("index")?)),

        "data_version" => to_json(store.data_version()),
        "export_json" => to_json(store.export_json()),
        "export_project_json" => to_json(store.export_project_json(a.get("project_id")?)),
        "import_json" => to_json(store.import_json(a.get("json")?, a.get::<ImportMode>("mode")?)),
        _ => return Err(format!("Unknown store method '{method}'.")),
    })
}

struct Args<'a>(&'a Value);

impl Args<'_> {
    fn get<T: DeserializeOwned>(&self, name: &str) -> Result<T, String> {
        let value = self.0.get(name).ok_or_else(|| format!("Missing argument '{name}'."))?;
        serde_json::from_value(value.clone()).map_err(|error| format!("Argument '{name}': {error}"))
    }

    /// An argument that may be left out or null.
    fn optional<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>, String> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(_) => self.get(name).map(Some),
        }
    }
}

fn to_json<T: serde::Serialize>(result: Result<T, CoreError>) -> Result<Value, CoreError> {
    result.and_then(|value| {
        serde_json::to_value(value).map_err(|error| CoreError::Storage { message: error.to_string() })
    })
}

fn bad_call(message: &str) -> Value {
    json!({ "error": { "kind": "bad_call", "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::IN_MEMORY;

    fn store() -> Arc<ProjectStore> {
        ProjectStore::open(IN_MEMORY.to_string()).unwrap()
    }

    fn ok(answer: Value) -> Value {
        assert!(answer.get("error").is_none(), "unexpected error: {answer}");
        answer["ok"].clone()
    }

    #[test]
    fn legacy_task_updates_preserve_commit_metadata_but_explicit_null_clears_it() {
        let store = ProjectStore::open(":memory:".into()).unwrap();
        let project = store.create_project("Git bridge".into()).unwrap();
        let lane = store.lanes(project.id.clone()).unwrap().remove(0);
        let (path, id) = crate::git::test_repository();
        store.set_project_repository(project.id.clone(), Some(path.clone())).unwrap();
        let mut task = store.create_task(lane.id, "Before".into(), false).unwrap();
        task.commit_id = Some(id);
        let saved = store.update_task(task).unwrap();
        store.set_project_repository(project.id, None).unwrap();
        std::fs::remove_dir_all(path).unwrap();
        let mut legacy = json!(saved);
        legacy.as_object_mut().unwrap().remove("commit_id");
        legacy.as_object_mut().unwrap().remove("commit_date");
        legacy["title"] = json!("Edited by Windows");
        let updated = ok(call(&store, "update_task", &json!({"task": legacy})));
        assert_eq!(updated["title"], "Edited by Windows");
        assert_eq!(updated["commit_id"], json!(saved.commit_id));
        assert_eq!(updated["commit_date"], json!(saved.commit_date));
        legacy["commit_id"] = Value::Null;
        let cleared = ok(call(&store, "update_task", &json!({"task": legacy})));
        assert!(cleared["commit_id"].is_null());
        assert!(cleared["commit_date"].is_null());
    }

    #[test]
    fn runs_store_methods_with_json_arguments() {
        let store = store();
        let project = ok(call(&store, "create_project", &json!({ "name": "Personal Website" })));
        assert_eq!(project["key"], "PW");
        let project_id = project["id"].as_str().unwrap();

        let lanes = ok(call(&store, "lanes", &json!({ "project_id": project_id })));
        let statuses: Vec<_> = lanes.as_array().unwrap().iter().map(|lane| lane["status"].clone()).collect();
        assert_eq!(statuses, [json!("backlog"), json!("todo"), json!("doing"), json!("done")]);

        let todo = lanes[1]["id"].as_str().unwrap();
        let mut task = ok(call(&store, "create_task", &json!({ "lane_id": todo, "title": "Write", "at_top": false })));
        assert_eq!(task["priority"], "none");
        task["priority"] = json!("high");
        task["due_date"] = json!("2026-12-01");
        let saved = ok(call(&store, "update_task", &json!({ "task": task })));
        assert_eq!(saved["priority"], "high");
        assert_eq!(saved["due_date"], "2026-12-01");
        let mut stale = task.clone();
        stale["priority"] = json!("none");
        let mut renamed = stale.clone();
        renamed["title"] = json!("Write more");
        let patched = ok(call(&store, "update_task_from", &json!({ "base": stale, "task": renamed })));
        assert_eq!((&patched["title"], &patched["priority"]), (&json!("Write more"), &json!("high")));

        let found = ok(call(&store, "search", &json!({ "query": "write", "limit": 10 })));
        assert_eq!(found["tasks"].as_array().unwrap().len(), 1);

        let history = ok(call(&store, "task_history", &json!({ "task_id": saved["id"] })));
        assert!(history.as_array().unwrap().iter().any(|change| change["field"] == "priority"));

        let exported = ok(call(&store, "export_json", &Value::Null));
        let fresh = self::store();
        let summary = ok(call(&fresh, "import_json", &json!({ "json": exported, "mode": "replace" })));
        assert_eq!(summary, json!({ "projects": 1, "tasks": 1 }));
    }

    #[test]
    fn lists_the_team_pages_tasks_since_a_time() {
        let store = store();
        let project = ok(call(&store, "create_project", &json!({ "name": "Website" })));
        let lanes = ok(call(&store, "lanes", &json!({ "project_id": project["id"] })));
        let task =
            ok(call(&store, "create_task", &json!({ "lane_id": lanes[1]["id"], "title": "Ship", "at_top": false })));

        let listed = ok(call(&store, "team_tasks", &json!({ "done_since": 0 })));

        assert_eq!(listed.as_array().unwrap().len(), 1);
        assert_eq!(listed[0]["id"], task["id"]);
        assert_eq!(call(&store, "team_tasks", &json!({}))["error"]["kind"], "bad_call");
    }

    #[test]
    fn answers_task_activity_by_task_id() {
        let store = store();
        let project = ok(call(&store, "create_project", &json!({ "name": "Website" })));
        let lanes = ok(call(&store, "lanes", &json!({ "project_id": project["id"] })));
        let task =
            ok(call(&store, "create_task", &json!({ "lane_id": lanes[1]["id"], "title": "Ship", "at_top": false })));

        let activity = ok(call(&store, "task_activity", &json!({ "project_id": project["id"] })));

        assert_eq!(activity.as_object().unwrap().len(), 1);
        assert!(activity[task["id"].as_str().unwrap()].is_i64(), "{activity}");
        assert_eq!(call(&store, "task_activity", &json!({}))["error"]["kind"], "bad_call");
    }

    #[test]
    fn moves_a_task_to_another_project() {
        let store = store();
        let from = ok(call(&store, "create_project", &json!({ "name": "Management" })));
        let to = ok(call(&store, "create_project", &json!({ "name": "Servers" })));
        let lanes = ok(call(&store, "lanes", &json!({ "project_id": from["id"] })));
        let task =
            ok(call(&store, "create_task", &json!({ "lane_id": lanes[1]["id"], "title": "Ship", "at_top": false })));

        let moved = ok(call(&store, "move_task_to_project", &json!({ "id": task["id"], "project_id": to["id"] })));

        assert_eq!((moved["project_id"].clone(), moved["number"].clone()), (to["id"].clone(), json!(1)));
        assert_eq!(call(&store, "move_task_to_project", &json!({ "id": task["id"] }))["error"]["kind"], "bad_call");
    }

    #[test]
    fn ticks_a_checklist_item_in_the_notes() {
        let store = store();
        let project = ok(call(&store, "create_project", &json!({ "name": "Website" })));
        let lanes = ok(call(&store, "lanes", &json!({ "project_id": project["id"] })));
        let task =
            ok(call(&store, "create_task", &json!({ "lane_id": lanes[1]["id"], "title": "Ship", "at_top": false })));
        let mut edited = task.clone();
        edited["notes"] = json!("- [ ] Backup");
        ok(call(&store, "update_task", &json!({ "task": edited })));

        let arguments = json!({ "id": task["id"], "line": 0, "expected": "- [ ] Backup", "checked": true });
        let ticked = ok(call(&store, "set_checklist_item", &arguments));

        assert_eq!(ticked["notes"], "- [x] Backup");
        let history = ok(call(&store, "task_history", &json!({ "task_id": task["id"] })));
        let newest = &history[0];
        assert_eq!((newest["field"].clone(), newest["new_value"].clone()), (json!("checked"), json!("Backup")));
    }

    #[test]
    fn sets_and_lists_the_people_on_a_project() {
        let store = store();
        let project = ok(call(&store, "create_project", &json!({ "name": "Website" })));

        let arguments = json!({ "project_id": project["id"], "lead": "Sam", "members": ["Lee"] });
        let people = ok(call(&store, "set_project_people", &arguments));

        assert_eq!(people[0]["role"], "lead");
        assert_eq!(ok(call(&store, "project_people", &json!({}))), people);
    }

    #[test]
    fn claims_and_releases_tasks_for_agents() {
        let store = store();
        let project = ok(call(&store, "create_project", &json!({ "name": "Website" })));
        let lanes = ok(call(&store, "lanes", &json!({ "project_id": project["id"] })));
        let task =
            ok(call(&store, "create_task", &json!({ "lane_id": lanes[1]["id"], "title": "Ship", "at_top": false })));

        let claimed = ok(call(&store, "claim_task", &json!({ "id": task["id"], "agent": "Claude" })));
        assert_eq!((claimed["agent"].clone(), claimed["agent_session"].clone()), (json!("claude"), json!("working")));
        assert_eq!(claimed["status"], "doing");
        let refused = call(&store, "claim_task", &json!({ "id": task["id"], "agent": "codex" }));
        assert_eq!(refused["error"]["kind"], "invalid_input");

        let blocked = ok(call(&store, "set_agent_session", &json!({ "id": task["id"], "session": "blocked" })));
        assert_eq!(blocked["agent_session"], "blocked");
        let released = ok(call(&store, "release_task", &json!({ "id": task["id"], "agent": null })));
        assert_eq!((released["agent"].clone(), released["agent_session"].clone()), (json!("claude"), json!("idle")));
        let taken = ok(call(&store, "claim_task", &json!({ "id": task["id"], "agent": "codex", "force": false })));
        assert_eq!(taken["agent"], "codex");
    }

    #[test]
    fn creates_a_project_from_a_draft() {
        let store = store();
        let draft = json!({
            "name": "Apartment Move", "key": "", "icon": "house.fill", "color": "",
            "theme_colors": ["#f2a65a"], "theme_mode": "dark", "theme_intensity": 60, "theme_grain": 10
        });
        let project = ok(call(&store, "create_project_from", &json!({ "draft": draft })));
        assert_eq!(project["key"], "AM");
        assert_eq!(project["theme_colors"], json!(["#F2A65A"]));
        assert_eq!(project["theme_mode"], "dark");
    }

    #[test]
    fn sets_fires_snoozes_dismisses_and_clears_reminders() {
        let store = store();
        let project = ok(call(&store, "create_project", &json!({ "name": "Website" })));
        let lanes = ok(call(&store, "lanes", &json!({ "project_id": project["id"] })));
        let task =
            ok(call(&store, "create_task", &json!({ "lane_id": lanes[1]["id"], "title": "Ship", "at_top": false })));
        let set = json!({
            "task_id": task["id"], "remind_on": "2020-01-31", "person": "Sam Lee", "note": "Renew",
            "action": "copy", "repeat_months": 1
        });
        let reminder = ok(call(&store, "set_reminder", &set));
        assert_eq!((reminder["action"].clone(), reminder["task_key"].clone()), (json!("copy"), json!("WEB-1")));
        assert_eq!(ok(call(&store, "reminders", &json!({}))).as_array().unwrap().len(), 1);
        let bad = json!({
            "task_id": task["id"], "remind_on": "2020-01-31", "person": "Sam Lee", "note": "",
            "action": "later", "repeat_months": 0
        });
        assert_eq!(call(&store, "set_reminder", &bad)["error"]["kind"], "bad_call");

        let dry = ok(call(&store, "fire_reminders", &json!({ "today": "2020-03-01", "dry_run": true })));
        assert_eq!(dry.as_array().unwrap().len(), 1);
        let fired = ok(call(&store, "fire_reminders", &json!({ "today": "2020-03-01", "dry_run": false })));
        assert!(fired[0]["new_task_id"].is_string(), "{fired}");
        let new_id = fired[0]["new_task_id"].clone();

        let snoozed = ok(call(&store, "snooze_reminder", &json!({ "task_id": new_id, "until": "2020-03-08" })));
        assert_eq!(snoozed["remind_on"], "2020-03-08");
        let dismissed = ok(call(&store, "dismiss_reminder", &json!({ "task_id": new_id })));
        assert!(dismissed["dismissed_at"].is_i64());
        assert!(ok(call(&store, "clear_reminder", &json!({ "task_id": new_id }))).is_null());
        assert!(ok(call(&store, "reminders", &json!({}))).as_array().unwrap().is_empty());
    }

    #[test]
    fn adds_and_deletes_reminder_notes() {
        let store = store();
        let project = ok(call(&store, "create_project", &json!({ "name": "Website" })));
        let lanes = ok(call(&store, "lanes", &json!({ "project_id": project["id"] })));
        let task =
            ok(call(&store, "create_task", &json!({ "lane_id": lanes[1]["id"], "title": "Ship", "at_top": false })));
        let set = json!({
            "task_id": task["id"], "remind_on": "2030-01-31", "person": "Sam Lee", "note": "",
            "action": "remind", "repeat_months": 0
        });
        ok(call(&store, "set_reminder", &set));
        let note = ok(call(&store, "add_reminder_note", &json!({ "task_id": task["id"], "body": " Called " })));
        assert_eq!(note["body"], "Called");
        let listed = ok(call(&store, "reminders", &json!({})));
        assert_eq!(listed[0]["notes"][0]["id"], note["id"]);
        let refused = call(&store, "add_reminder_note", &json!({ "task_id": task["id"], "body": "a\nb" }));
        assert_eq!(refused["error"]["kind"], "invalid_input");
        assert!(ok(call(&store, "delete_reminder_note", &json!({ "id": note["id"] }))).is_null());
        let listed = ok(call(&store, "reminders", &json!({})));
        assert_eq!(listed[0]["notes"], json!([]));
        assert_eq!(call(&store, "delete_reminder_note", &json!({ "id": "nope" }))["error"]["kind"], "not_found");
    }

    #[test]
    fn sets_and_lists_devices() {
        let store = store();
        let project = ok(call(&store, "create_project", &json!({ "name": "Help Desk" })));
        let lanes = ok(call(&store, "lanes", &json!({ "project_id": project["id"] })));
        let task =
            ok(call(&store, "create_task", &json!({ "lane_id": lanes[1]["id"], "title": "Ship", "at_top": false })));

        let saved = ok(call(&store, "set_task_device", &json!({ "id": task["id"], "device": "acme-lt-042" })));

        assert_eq!(saved["device"], "ACME-LT-042");
        assert_eq!(ok(call(&store, "device_names", &json!({}))), json!(["ACME-LT-042"]));
        let listed = ok(call(&store, "device_tasks", &json!({ "device": "ACME-LT-042" })));
        assert_eq!((listed["open"].clone(), listed["done"].clone()), (json!(1), json!(0)));
        let others = ok(call(&store, "device_tasks", &json!({ "device": "ACME-LT-042", "except": task["id"] })));
        assert_eq!(others["tasks"], json!([]));
        let refused = call(&store, "device_tasks", &json!({ "device": " " }));
        assert_eq!(refused["error"]["kind"], "invalid_input");
    }

    #[test]
    fn adds_and_removes_devices() {
        let store = store();
        let project = ok(call(&store, "create_project", &json!({ "name": "Help Desk" })));
        let lanes = ok(call(&store, "lanes", &json!({ "project_id": project["id"] })));
        let task =
            ok(call(&store, "create_task", &json!({ "lane_id": lanes[1]["id"], "title": "Ship", "at_top": false })));
        let add =
            |id: &Value, devices: Value| call(&store, "add_task_devices", &json!({ "id": id, "devices": devices }));

        let saved = ok(add(&task["id"], json!(["acme-lt-042", "ACME-PC-007"])));
        assert_eq!(saved["devices"], json!(["ACME-LT-042", "ACME-PC-007"]));
        assert_eq!(saved["device"], "ACME-LT-042");
        let saved = ok(call(&store, "remove_task_device", &json!({ "id": task["id"], "device": "acme-lt-042" })));
        assert_eq!(saved["devices"], json!(["ACME-PC-007"]));
        assert_eq!(add(&task["id"], json!(["ACME_LT"]))["error"]["kind"], "invalid_input");
        assert_eq!(add(&json!("missing"), json!(["ACME-PC-1"]))["error"]["kind"], "not_found");
    }

    #[test]
    fn reports_store_errors_by_kind() {
        let store = store();
        let answer = call(&store, "delete_task", &json!({ "id": "missing" }));
        assert_eq!(answer["error"]["kind"], "not_found");
        let answer = call(&store, "create_project", &json!({ "name": "  " }));
        assert_eq!(answer["error"]["kind"], "invalid_input");
    }

    #[test]
    fn refuses_unknown_methods_and_bad_arguments() {
        let store = store();
        assert_eq!(call(&store, "drop_everything", &Value::Null)["error"]["kind"], "bad_call");
        assert_eq!(call(&store, "lanes", &json!({}))["error"]["kind"], "bad_call");
        assert_eq!(
            call(&store, "move_task", &json!({ "id": "x", "lane_id": "y", "index": -1 }))["error"]["kind"],
            "bad_call"
        );
    }

    #[test]
    fn saves_project_settings_in_one_call() {
        let store = store();
        let project = ok(call(&store, "create_project", &json!({ "name": "Website" })));
        let mut label =
            ok(call(&store, "create_label", &json!({ "project_id": project["id"], "name": "Bug", "color": "red" })));
        label["name"] = json!("Defect");
        let args = json!({ "project": project, "labels": [label], "new_label_name": "Design", "new_label_color": "pink", "repository": null });
        ok(call(&store, "save_project_settings", &args));
        let labels = ok(call(&store, "labels", &json!({ "project_id": project["id"] })));
        let names: Vec<_> = labels.as_array().unwrap().iter().map(|label| label["name"].clone()).collect();
        assert_eq!(names, [json!("Defect"), json!("Design")]);
    }
}
