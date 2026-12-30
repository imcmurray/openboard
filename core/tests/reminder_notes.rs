//! Reminder notes (spec acceptance criteria 1-12), through the public API only.

use openboard_core::{
    CoreError, ImportMode, Project, ProjectStore, ReminderAction, TaskItem, TaskReminder, TaskStatus, ffi,
};
use serde_json::{Value, json};
use std::sync::Arc;

fn fixture() -> (Arc<ProjectStore>, Project, TaskItem) {
    let store = ProjectStore::open(":memory:".into()).unwrap();
    let project = store.create_project("Website".into()).unwrap();
    let lane = store.lanes(project.id.clone()).unwrap().into_iter().find(|l| l.status == TaskStatus::Todo).unwrap();
    let task = store.create_task(lane.id, "Renew cert".into(), false).unwrap();
    (store, project, task)
}

fn remind(store: &ProjectStore, task: &TaskItem, on: &str, action: ReminderAction, repeat: u32) -> TaskReminder {
    store.set_reminder(task.id.clone(), on.into(), "Sam Lee".into(), "Renew".into(), action, repeat).unwrap()
}

fn is_invalid<T: std::fmt::Debug>(result: Result<T, CoreError>) -> bool {
    matches!(result, Err(CoreError::InvalidInput { .. }))
}

fn history_values(store: &ProjectStore, task: &TaskItem) -> Vec<String> {
    store.task_history(task.id.clone()).unwrap().into_iter().map(|c| c.new_value).collect()
}

#[test]
fn adds_a_note_with_actor_trimmed_body_and_lists_it() {
    let (store, _, task) = fixture();
    remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    store.set_actor("Sam Lee");
    let note = store.add_reminder_note(task.id.clone(), "  Called the vendor  ".into()).unwrap();
    assert!(!note.id.is_empty());
    assert_eq!(note.author, "Sam Lee");
    assert_eq!(note.body, "Called the vendor");
    assert!(note.created_at > 0);
    assert_eq!(store.reminders().unwrap()[0].notes, vec![note]);
}

#[test]
fn refuses_bad_notes_without_writing_anything() {
    let (store, _, task) = fixture();
    // No reminder yet.
    assert!(is_invalid(store.add_reminder_note(task.id.clone(), "hi".into())));
    assert!(matches!(store.add_reminder_note("missing".into(), "hi".into()), Err(CoreError::NotFound { .. })));
    remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    let before = store.task_history(task.id.clone()).unwrap().len();
    for body in ["", "   ", "a\nb", "a\rb", "a\tb", &"x".repeat(501)] {
        assert!(is_invalid(store.add_reminder_note(task.id.clone(), body.into())), "{body:?}");
    }
    assert!(store.reminders().unwrap()[0].notes.is_empty());
    assert_eq!(store.task_history(task.id.clone()).unwrap().len(), before);
    store.add_reminder_note(task.id.clone(), "x".repeat(500)).unwrap();
    assert_eq!(store.reminders().unwrap()[0].notes.len(), 1);
}

#[test]
fn notes_come_back_newest_first() {
    let (store, _, task) = fixture();
    remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    for body in ["one", "two", "three"] {
        store.add_reminder_note(task.id.clone(), body.into()).unwrap();
    }
    let notes = store.reminders().unwrap().remove(0).notes;
    let bodies: Vec<&str> = notes.iter().map(|n| n.body.as_str()).collect();
    assert_eq!(bodies, ["three", "two", "one"]);
    assert!(notes[0].created_at > notes[1].created_at && notes[1].created_at > notes[2].created_at);
}

#[test]
fn notes_are_recorded_in_history() {
    let (store, _, task) = fixture();
    remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    store.set_actor("Sam Lee");
    let note = store.add_reminder_note(task.id.clone(), "Called".into()).unwrap();
    let added = store.task_history(task.id.clone()).unwrap().into_iter().find(|c| c.new_value == "note added: Called");
    let added = added.expect("note added entry");
    assert_eq!((added.field.as_str(), added.old_value.as_str(), added.actor.as_str()), ("reminder", "", "Sam Lee"));
    store.delete_reminder_note(note.id, false).unwrap();
    assert!(history_values(&store, &task).contains(&"note removed: Called".to_string()));
}

#[test]
fn only_the_author_deletes_unless_any_author() {
    let (store, _, task) = fixture();
    remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    store.set_actor("Sam Lee");
    let note = store.add_reminder_note(task.id.clone(), "mine".into()).unwrap();
    store.set_actor("Alex");
    assert!(is_invalid(store.delete_reminder_note(note.id.clone(), false)));
    assert_eq!(store.reminders().unwrap()[0].notes.len(), 1);
    store.delete_reminder_note(note.id.clone(), true).unwrap();
    assert!(store.reminders().unwrap()[0].notes.is_empty());

    store.set_actor("Sam Lee");
    let again = store.add_reminder_note(task.id.clone(), "again".into()).unwrap();
    store.delete_reminder_note(again.id, false).unwrap();
    assert!(matches!(store.delete_reminder_note("nope".into(), false), Err(CoreError::NotFound { .. })));
    assert!(matches!(store.delete_reminder_note("nope".into(), true), Err(CoreError::NotFound { .. })));
}

#[test]
fn clear_reminder_drops_notes() {
    let (store, _, task) = fixture();
    remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    store.add_reminder_note(task.id.clone(), "gone soon".into()).unwrap();
    store.clear_reminder(task.id.clone()).unwrap();
    assert!(store.reminders().unwrap().is_empty());
    let fresh = remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    assert!(fresh.notes.is_empty());
    assert!(store.reminders().unwrap()[0].notes.is_empty());
}

#[test]
fn set_reminder_keeps_notes() {
    let (store, _, task) = fixture();
    remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    store.set_actor("Sam Lee");
    store.add_reminder_note(task.id.clone(), "one".into()).unwrap();
    store.add_reminder_note(task.id.clone(), "two".into()).unwrap();
    let before = store.reminders().unwrap().remove(0).notes;
    let answer = remind(&store, &task, "2032-02-02", ReminderAction::Reopen, 6);
    assert_eq!(answer.notes, before);
    assert_eq!(store.reminders().unwrap()[0].notes, before);
}

#[test]
fn a_repeating_copy_moves_the_notes_to_the_new_item() {
    let (store, project, task) = fixture();
    remind(&store, &task, "2020-01-31", ReminderAction::Copy, 1);
    store.set_actor("Sam Lee");
    store.add_reminder_note(task.id.clone(), "keep me".into()).unwrap();
    let before = store.reminders().unwrap().remove(0).notes;
    let fired = store.fire_reminders("2020-03-01".into(), false).unwrap();
    let new_id = fired[0].new_task_id.clone().unwrap();
    let reminders = store.reminders().unwrap();
    assert_eq!(reminders.len(), 1);
    assert_eq!(reminders[0].task_id.as_deref(), Some(new_id.as_str()));
    assert_eq!(reminders[0].notes, before);
    assert_eq!(store.tasks(project.id).unwrap().len(), 2);
}

#[test]
fn a_copy_without_repeat_leaves_the_notes_on_the_old_item() {
    let (store, _, task) = fixture();
    remind(&store, &task, "2020-01-31", ReminderAction::Copy, 0);
    store.add_reminder_note(task.id.clone(), "stay".into()).unwrap();
    let fired = store.fire_reminders("2020-03-01".into(), false).unwrap();
    assert!(fired[0].new_task_id.is_some());
    let reminders = store.reminders().unwrap();
    assert_eq!(reminders.len(), 1);
    assert_eq!(reminders[0].task_id.as_deref(), Some(task.id.as_str()));
    assert_eq!(reminders[0].notes.len(), 1);
}

#[test]
fn remind_and_reopen_firings_leave_notes_alone() {
    for action in [ReminderAction::Remind, ReminderAction::Reopen] {
        let (store, _, task) = fixture();
        remind(&store, &task, "2020-01-01", action, 0);
        store.add_reminder_note(task.id.clone(), "n".into()).unwrap();
        let before = store.reminders().unwrap().remove(0).notes;
        store.fire_reminders("2020-03-01".into(), false).unwrap();
        assert_eq!(store.reminders().unwrap()[0].notes, before);
    }
}

#[test]
fn rename_person_renames_note_authors() {
    let (store, _, task) = fixture();
    remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    store.set_actor("Sam Lee");
    store.add_reminder_note(task.id.clone(), "n".into()).unwrap();
    store.rename_person("Sam Lee".into(), "Sam Lee-Kim".into()).unwrap();
    assert_eq!(store.reminders().unwrap()[0].notes[0].author, "Sam Lee-Kim");
}

fn with_notes() -> (Arc<ProjectStore>, TaskItem) {
    let (store, _, task) = fixture();
    remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    store.set_actor("Sam Lee");
    store.add_reminder_note(task.id.clone(), "first".into()).unwrap();
    store.add_reminder_note(task.id.clone(), "second".into()).unwrap();
    (store, task)
}

#[test]
fn export_carries_notes_and_import_is_idempotent() {
    let (store, _) = with_notes();
    let exported = store.export_json().unwrap();
    let file: Value = serde_json::from_str(&exported).unwrap();
    assert_eq!(file["version"], 17);
    assert_eq!(file["reminders"][0]["notes"].as_array().unwrap().len(), 2);

    let target = ProjectStore::open(":memory:".into()).unwrap();
    target.import_json(exported.clone(), ImportMode::Merge).unwrap();
    assert_eq!(target.reminders().unwrap(), store.reminders().unwrap());
    target.import_json(exported.clone(), ImportMode::Merge).unwrap();
    assert_eq!(target.reminders().unwrap(), store.reminders().unwrap());
    target.import_json(exported, ImportMode::Replace).unwrap();
    assert_eq!(target.reminders().unwrap(), store.reminders().unwrap());
}

#[test]
fn an_older_file_brings_no_notes_and_removes_none() {
    let (store, _) = with_notes();
    let mut file: Value = serde_json::from_str(&store.export_json().unwrap()).unwrap();
    file["version"] = json!(15);
    for reminder in file["reminders"].as_array_mut().unwrap() {
        reminder.as_object_mut().unwrap().remove("notes");
    }
    store.import_json(file.to_string(), ImportMode::Merge).unwrap();
    assert_eq!(store.reminders().unwrap()[0].notes.len(), 2);

    let fresh = ProjectStore::open(":memory:".into()).unwrap();
    fresh.import_json(file.to_string(), ImportMode::Merge).unwrap();
    assert!(fresh.reminders().unwrap()[0].notes.is_empty());
}

#[test]
fn import_drops_invalid_notes_silently() {
    let (store, _) = with_notes();
    let mut file: Value = serde_json::from_str(&store.export_json().unwrap()).unwrap();
    let good = file["reminders"][0]["notes"][0].clone();
    let with = |body: &str, id: &str| {
        let mut note = good.clone();
        note["body"] = json!(body);
        note["id"] = json!(id);
        note
    };
    file["reminders"][0]["notes"] = json!([
        good,
        with("   ", "n-empty"),
        with("a\nb", "n-multi"),
        with(&"x".repeat(501), "n-long"),
        with("fine", ""),
    ]);
    let fresh = ProjectStore::open(":memory:".into()).unwrap();
    fresh.import_json(file.to_string(), ImportMode::Merge).unwrap();
    assert_eq!(fresh.reminders().unwrap()[0].notes.len(), 1);
}

#[test]
fn ffi_adds_and_deletes_with_any_author_defaulting_to_false() {
    let (store, _, task) = fixture();
    remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    store.set_actor("Sam Lee");
    let added = ffi::call(&store, "add_reminder_note", &json!({ "task_id": task.id, "body": "hello" }));
    assert!(added.get("error").is_none(), "{added}");
    let id = added["ok"]["id"].as_str().unwrap().to_string();
    assert_eq!(added["ok"]["body"], "hello");

    store.set_actor("Alex");
    let refused = ffi::call(&store, "delete_reminder_note", &json!({ "id": id }));
    assert_eq!(refused["error"]["kind"], "invalid_input");
    store.set_actor("Sam Lee");
    let deleted = ffi::call(&store, "delete_reminder_note", &json!({ "id": id }));
    assert_eq!(deleted, json!({ "ok": null }));
    assert!(store.reminders().unwrap()[0].notes.is_empty());
}

#[test]
fn a_store_from_before_notes_migrates_and_lists_reminders_without_notes() {
    let dir = std::env::temp_dir().join(format!("openboard-notes-migrate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("board.db");
    let path_text = path.to_string_lossy().to_string();
    {
        let (store, task) = {
            let store = ProjectStore::open(path_text.clone()).unwrap();
            let project = store.create_project("Website".into()).unwrap();
            let lane =
                store.lanes(project.id.clone()).unwrap().into_iter().find(|l| l.status == TaskStatus::Todo).unwrap();
            let task = store.create_task(lane.id, "Renew".into(), false).unwrap();
            (store, task)
        };
        remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
    }
    {
        // Roll the schema back to just before `add_reminder_notes`.
        let connection = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap();
        connection
            .execute_batch(
                "DROP INDEX task_by_device; ALTER TABLE task DROP COLUMN device; DROP TABLE task_reminder_note;",
            )
            .unwrap();
        connection.pragma_update(None, "user_version", version - 2).unwrap();
    }
    let store = ProjectStore::open(path_text).unwrap();
    let reminders = store.reminders().unwrap();
    assert_eq!(reminders.len(), 1);
    assert!(reminders[0].notes.is_empty());
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}
