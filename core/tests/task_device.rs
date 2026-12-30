//! The device name on a task, through the public API.

use openboard_core::{
    CoreError, ImportMode, Project, ProjectStore, ReminderAction, TaskChange, TaskItem, TaskStatus, ffi,
    normalize_device,
};
use serde_json::{Value, json};
use std::sync::Arc;

const BAD_CHARACTERS: &str = "A device name can use only letters (A to Z), digits and hyphens.";
const TOO_LONG: &str = "A device name is at most 63 characters.";

fn store() -> Arc<ProjectStore> {
    ProjectStore::open(":memory:".into()).unwrap()
}

fn lane(store: &ProjectStore, project: &Project, status: TaskStatus) -> String {
    store.lanes(project.id.clone()).unwrap().into_iter().find(|l| l.status == status).unwrap().id
}

fn task(store: &ProjectStore, project: &Project, status: TaskStatus, title: &str) -> TaskItem {
    store.create_task(lane(store, project, status), title.into(), false).unwrap()
}

fn fixture() -> (Arc<ProjectStore>, Project, TaskItem) {
    let store = store();
    let project = store.create_project("Help Desk".into()).unwrap();
    let item = task(&store, &project, TaskStatus::Todo, "Screen flickers");
    (store, project, item)
}

fn set(store: &ProjectStore, item: &TaskItem, device: &str) -> TaskItem {
    store.set_task_device(item.id.clone(), device.into()).unwrap()
}

fn reload(store: &ProjectStore, item: &TaskItem) -> TaskItem {
    store.tasks(item.project_id.clone()).unwrap().into_iter().find(|t| t.id == item.id).unwrap()
}

fn device_history(store: &ProjectStore, item: &TaskItem) -> Vec<TaskChange> {
    store.task_history(item.id.clone()).unwrap().into_iter().filter(|c| c.field == "device").collect()
}

fn ids(items: &[TaskItem]) -> Vec<&str> {
    items.iter().map(|t| t.id.as_str()).collect()
}

fn invalid_message<T: std::fmt::Debug>(result: Result<T, CoreError>) -> String {
    match result {
        Err(error @ CoreError::InvalidInput { .. }) => error.to_string(),
        other => panic!("expected invalid input, got {other:?}"),
    }
}

/// A temporary directory removed when the test ends.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("openboard-device-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// Criterion 1.
#[test]
fn a_store_from_before_devices_migrates_with_its_tasks_and_history() {
    let folder = Folder::new("migrate");
    let path = folder.0.join("board.db");
    let path_text = path.to_string_lossy().to_string();
    let (before, history) = {
        let store = ProjectStore::open(path_text.clone()).unwrap();
        let project = store.create_project("Help Desk".into()).unwrap();
        let item = task(&store, &project, TaskStatus::Todo, "Screen flickers");
        store.set_task_assignee(item.id.clone(), "Sam Lee".into()).unwrap();
        (reload(&store, &item), store.task_history(item.id.clone()).unwrap())
    };
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap();
        connection.execute_batch("DROP TABLE task_device;").unwrap();
        connection.pragma_update(None, "user_version", version - 2).unwrap();
    }
    let store = ProjectStore::open(path_text).unwrap();
    let after = reload(&store, &before);
    assert_eq!(after.device, "");
    assert_eq!(after, before);
    assert_eq!(store.task_history(before.id.clone()).unwrap(), history);
    assert_eq!(set(&store, &after, "acme-pc-1").device, "ACME-PC-1");
}

// Criterion 2, item 5.
#[test]
fn setting_the_device_normalizes_records_once_and_clears() {
    let (store, _, item) = fixture();
    assert_eq!(item.device, "");
    store.set_actor("Sam Lee");

    assert_eq!(set(&store, &item, "  acme-lt-042 ").device, "ACME-LT-042");
    let entries = device_history(&store, &item);
    assert_eq!(entries.len(), 1);
    assert_eq!(
        (entries[0].old_value.as_str(), entries[0].new_value.as_str(), entries[0].actor.as_str()),
        ("", "ACME-LT-042", "Sam Lee")
    );

    assert_eq!(set(&store, &item, "Acme-LT-042").device, "ACME-LT-042");
    assert_eq!(set(&store, &item, " ACME-LT-042 ").device, "ACME-LT-042");
    assert_eq!(device_history(&store, &item).len(), 1);

    assert_eq!(set(&store, &item, "").device, "");
    let entries = device_history(&store, &item);
    assert_eq!(entries.len(), 2);
    assert_eq!((entries[0].old_value.as_str(), entries[0].new_value.as_str()), ("ACME-LT-042", ""));
    assert_eq!(reload(&store, &item).device, "");
    // Clearing an empty device records nothing.
    set(&store, &item, "   ");
    assert_eq!(device_history(&store, &item).len(), 2);
}

#[test]
fn setting_the_device_of_a_missing_task_is_not_found() {
    let store = store();
    let result = store.set_task_device("missing".into(), "ACME-PC-1".into());
    assert!(matches!(result, Err(CoreError::NotFound { .. })), "{result:?}");
}

// Criterion 3, items 1 to 4.
#[test]
fn name_rules_are_enforced_and_a_refusal_changes_nothing() {
    let (store, _, item) = fixture();
    let longest = "a".repeat(63);
    assert_eq!(set(&store, &item, &format!("  {longest}  ")).device, longest.to_uppercase());
    set(&store, &item, "ACME-LT-042");
    let before = reload(&store, &item);
    let history = store.task_history(item.id.clone()).unwrap();

    let bad = ["ACME LT", "ACME_LT", "ACME.LT", "ÄCME", "ACME\tLT", "ACME\u{7}LT", "ACMÉ", "ＡＣＭＥ"];
    for name in bad {
        let message = invalid_message(store.set_task_device(item.id.clone(), name.into()));
        assert!(message.contains(BAD_CHARACTERS), "{name:?}: {message}");
    }
    let message = invalid_message(store.set_task_device(item.id.clone(), "A".repeat(64)));
    assert!(message.contains(TOO_LONG), "{message}");
    // The character check comes first.
    let message = invalid_message(store.set_task_device(item.id.clone(), "_".repeat(70)));
    assert!(message.contains(BAD_CHARACTERS), "{message}");

    assert_eq!(reload(&store, &item), before);
    assert_eq!(store.task_history(item.id.clone()).unwrap(), history);

    for name in ["-", "-ACME", "ACME-", "a--1"] {
        assert_eq!(normalize_device(name).unwrap(), name.to_uppercase());
    }
    assert_eq!(normalize_device("   ").unwrap(), "");
}

// Criterion 4, item 6.
#[test]
fn saves_from_clients_never_change_the_device() {
    let (store, _, item) = fixture();
    set(&store, &item, "ACME-LT-042");

    for (index, device) in [None, Some("ACME-OLD-1"), Some("")].into_iter().enumerate() {
        let mut json = json!(reload(&store, &item));
        let title = format!("Title {index}");
        json["title"] = json!(title);
        match device {
            Some(value) => json["device"] = json!(value),
            None => {
                json.as_object_mut().unwrap().remove("device");
            }
        }
        let answer = ffi::call(&store, "update_task", &json!({ "task": json }));
        assert!(answer.get("error").is_none(), "{answer}");
        assert_eq!(answer["ok"]["title"], title.as_str());
        assert_eq!(answer["ok"]["device"], "ACME-LT-042", "update_task with {device:?}");

        let base = json!(reload(&store, &item));
        let mut edited = base.clone();
        let title = format!("Patched {index}");
        edited["title"] = json!(title);
        match device {
            Some(value) => edited["device"] = json!(value),
            None => {
                edited.as_object_mut().unwrap().remove("device");
            }
        }
        let answer = ffi::call(&store, "update_task_from", &json!({ "base": base, "task": edited }));
        assert!(answer.get("error").is_none(), "{answer}");
        assert_eq!(answer["ok"]["title"], title.as_str());
        assert_eq!(answer["ok"]["device"], "ACME-LT-042", "update_task_from with {device:?}");
    }
    assert_eq!(reload(&store, &item).device, "ACME-LT-042");
    assert_eq!(device_history(&store, &item).len(), 1);
}

// Criterion 5, items 6 and 8.
#[test]
fn the_device_survives_moves_archive_restore_and_another_project() {
    let (store, project, item) = fixture();
    set(&store, &item, "ACME-LT-042");
    let done = lane(&store, &project, TaskStatus::Done);
    assert_eq!(store.move_task(item.id.clone(), done, 0).unwrap().device, "ACME-LT-042");
    assert_eq!(store.set_task_status(item.id.clone(), TaskStatus::Doing).unwrap().device, "ACME-LT-042");
    assert_eq!(store.archive_task(item.id.clone()).unwrap().device, "ACME-LT-042");
    assert_eq!(store.restore_task(item.id.clone()).unwrap().device, "ACME-LT-042");
    let other = store.create_project("Servers".into()).unwrap();
    let moved = store.move_task_to_project(item.id.clone(), other.id.clone()).unwrap();
    assert_eq!((moved.project_id, moved.device.as_str()), (other.id, "ACME-LT-042"));
}

#[test]
fn a_reminder_copy_carries_the_device() {
    let (store, project, item) = fixture();
    set(&store, &item, "ACME-LT-042");
    store
        .set_reminder(item.id.clone(), "2020-01-31".into(), "Sam Lee".into(), "".into(), ReminderAction::Copy, 0)
        .unwrap();
    let fired = store.fire_reminders("2020-03-01".into(), false).unwrap();
    let new_id = fired[0].new_task_id.clone().unwrap();
    let copy = store.tasks(project.id).unwrap().into_iter().find(|t| t.id == new_id).unwrap();
    assert_eq!(copy.device, "ACME-LT-042");
}

// Criterion 6, item 7.
#[test]
fn undo_restores_the_old_device_and_refuses_after_another_change() {
    let (store, _, item) = fixture();
    set(&store, &item, "ACME-LT-042");
    set(&store, &item, "ACME-PC-007");
    let newest = device_history(&store, &item).remove(0);

    let restored = store.revert_change(item.id.clone(), newest.seq).unwrap();
    assert_eq!(restored.device, "ACME-LT-042");

    // The same entry again: the device is no longer what that entry set.
    let message = invalid_message(store.revert_change(item.id.clone(), newest.seq));
    assert!(message.contains("changed again since"), "{message}");
    assert_eq!(reload(&store, &item).device, "ACME-LT-042");

    set(&store, &item, "");
    let cleared = device_history(&store, &item).remove(0);
    set(&store, &item, "ACME-SR-1");
    // Another device on the task doesn't stop the cleared one from coming back.
    let restored = store.revert_change(item.id.clone(), cleared.seq).unwrap();
    assert_eq!(restored.devices, ["ACME-SR-1", "ACME-LT-042"]);
    // It is back now, so the same entry can't bring it back again.
    let message = invalid_message(store.revert_change(item.id.clone(), cleared.seq));
    assert!(message.contains("changed again since"), "{message}");
    assert_eq!(reload(&store, &item).devices, ["ACME-SR-1", "ACME-LT-042"]);
}

// Criterion 7, item 15.
#[test]
fn search_finds_by_device_and_ranks_an_exact_name_above_text() {
    let store = store();
    let project = store.create_project("Help Desk".into()).unwrap();
    let in_title = task(&store, &project, TaskStatus::Todo, "Order a dock for acme-lt-042");
    let starts_title = task(&store, &project, TaskStatus::Todo, "acme-lt-042 spare charger");
    let in_notes = task(&store, &project, TaskStatus::Todo, "Order a cable");
    let mut edited = in_notes.clone();
    edited.notes = "Plugs into acme-lt-042".into();
    store.update_task(edited).unwrap();
    let owner = task(&store, &project, TaskStatus::Todo, "Screen flickers");
    set(&store, &owner, "ACME-LT-042");

    for query in ["ACME-LT-042", "acme-lt-042", "Acme-Lt-042"] {
        let found = store.search_tasks(query.into(), 10).unwrap();
        assert_eq!(found.len(), 4, "{query}");
        assert_eq!(found[0].id, owner.id, "{query}: {:?}", found.iter().map(|t| &t.title).collect::<Vec<_>>());
        assert!(ids(&found).contains(&in_title.id.as_str()));
        assert!(ids(&found).contains(&starts_title.id.as_str()));
        assert!(ids(&found).contains(&in_notes.id.as_str()));
    }
    for query in ["acme-lt", "lt-04", "042", "screen lt-042"] {
        let found = store.search_tasks(query.into(), 10).unwrap();
        assert!(ids(&found).contains(&owner.id.as_str()), "{query}");
    }

    store.archive_task(owner.id.clone()).unwrap();
    let found = store.search_tasks("acme-lt-042".into(), 10).unwrap();
    assert!(!ids(&found).contains(&owner.id.as_str()));
}

#[test]
fn search_follows_a_changed_device() {
    let (store, _, item) = fixture();
    set(&store, &item, "ACME-LT-042");
    assert_eq!(store.search_tasks("acme-lt".into(), 10).unwrap().len(), 1);
    set(&store, &item, "ACME-PC-007");
    assert!(store.search_tasks("acme-lt".into(), 10).unwrap().is_empty());
    assert_eq!(store.search_tasks("acme-pc".into(), 10).unwrap().len(), 1);
}

// Criterion 8, items 12 and 13.
#[test]
fn device_tasks_lists_open_and_done_across_projects_newest_first() {
    let store = store();
    let first = store.create_project("Help Desk".into()).unwrap();
    let second = store.create_project("Servers".into()).unwrap();
    let mut made = Vec::new();
    for (project, status, title) in [
        (&first, TaskStatus::Todo, "one"),
        (&second, TaskStatus::Done, "two"),
        (&first, TaskStatus::Doing, "three"),
        (&second, TaskStatus::Backlog, "four"),
    ] {
        let item = task(&store, project, status, title);
        made.push(set(&store, &item, "ACME-LT-042"));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let unrelated = task(&store, &first, TaskStatus::Todo, "other device");
    set(&store, &unrelated, "ACME-LT-0420");
    task(&store, &first, TaskStatus::Todo, "no device");

    let listed = store.device_tasks("ACME-LT-042".into(), None).unwrap();
    assert_eq!(listed.device, "ACME-LT-042");
    assert_eq!((listed.open, listed.done), (3, 1));
    let titles: Vec<&str> = listed.tasks.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["four", "three", "two", "one"]);
    assert_eq!(store.device_tasks("  acme-lt-042 ".into(), None).unwrap(), listed);

    for (excluded, open, done) in [(&made[1], 3, 0), (&made[0], 2, 1)] {
        let rest = store.device_tasks("ACME-LT-042".into(), Some(excluded.id.clone())).unwrap();
        assert_eq!((rest.open, rest.done, rest.tasks.len()), (open, done, 3));
        assert!(!ids(&rest.tasks).contains(&excluded.id.as_str()));
    }

    let none = store.device_tasks("ACME-NOBODY".into(), None).unwrap();
    assert_eq!((none.open, none.done, none.tasks.len()), (0, 0, 0));
    for empty in ["", "   "] {
        let message = invalid_message(store.device_tasks(empty.into(), None));
        assert!(message.contains("Name a device."), "{message}");
    }
    invalid_message(store.device_tasks("ACME LT".into(), None));
}

// Criterion 9, items 10 and 14.
#[test]
fn archived_tasks_and_projects_are_left_out_of_lists_and_names() {
    let store = store();
    let open = store.create_project("Help Desk".into()).unwrap();
    let shut = store.create_project("Old Office".into()).unwrap();
    let kept = task(&store, &open, TaskStatus::Todo, "kept");
    let archived = task(&store, &open, TaskStatus::Done, "archived");
    let hidden = task(&store, &shut, TaskStatus::Todo, "hidden");
    let twin = task(&store, &open, TaskStatus::Todo, "twin");
    set(&store, &kept, "ACME-LT-1");
    set(&store, &twin, "ACME-LT-1");
    set(&store, &archived, "ACME-LT-1");
    set(&store, &hidden, "ACME-LT-1");
    let only_archived = task(&store, &open, TaskStatus::Todo, "only archived");
    set(&store, &only_archived, "ACME-PC-2");
    let only_shut = task(&store, &shut, TaskStatus::Todo, "only shut");
    set(&store, &only_shut, "ACME-SR-3");
    let zed = task(&store, &open, TaskStatus::Todo, "zed");
    set(&store, &zed, "ACME-ZZ-9");
    let aaa = task(&store, &open, TaskStatus::Todo, "aaa");
    set(&store, &aaa, "ACME-AA-1");
    task(&store, &open, TaskStatus::Todo, "none");
    assert_eq!(store.device_names().unwrap(), ["ACME-AA-1", "ACME-LT-1", "ACME-PC-2", "ACME-SR-3", "ACME-ZZ-9"]);

    store.archive_task(archived.id.clone()).unwrap();
    store.archive_task(only_archived.id.clone()).unwrap();
    store.set_project_archived(shut.id.clone(), true).unwrap();

    let listed = store.device_tasks("ACME-LT-1".into(), None).unwrap();
    assert_eq!((listed.open, listed.done, listed.tasks.len()), (2, 0, 2));
    assert!(ids(&listed.tasks).contains(&kept.id.as_str()) && ids(&listed.tasks).contains(&twin.id.as_str()));
    for gone in ["ACME-PC-2", "ACME-SR-3"] {
        let listed = store.device_tasks(gone.into(), None).unwrap();
        assert_eq!((listed.open, listed.done, listed.tasks.len()), (0, 0, 0), "{gone}");
    }
    assert_eq!(store.device_names().unwrap(), ["ACME-AA-1", "ACME-LT-1", "ACME-ZZ-9"]);
}

fn exported(store: &ProjectStore) -> Value {
    serde_json::from_str(&store.export_json().unwrap()).unwrap()
}

fn file_task<'a>(file: &'a mut Value, id: &str) -> &'a mut Value {
    file["tasks"].as_array_mut().unwrap().iter_mut().find(|t| t["id"] == id).unwrap()
}

// Criterion 11, item 16.
#[test]
fn a_version_17_export_keeps_devices_and_cleans_bad_ones() {
    let (store, project, first) = fixture();
    set(&store, &first, "ACME-LT-042");
    let second = task(&store, &project, TaskStatus::Done, "second");
    let third = task(&store, &project, TaskStatus::Todo, "third");
    let mut file = exported(&store);
    assert_eq!(file["version"], 18);
    assert_eq!(file_task(&mut file, &first.id)["device"], "ACME-LT-042");
    assert_eq!(file_task(&mut file, &second.id)["device"], "");
    // The rest is about a version 17 file, which has the single field only.
    file["version"] = json!(17);
    for item in file["tasks"].as_array_mut().unwrap() {
        item.as_object_mut().unwrap().remove("devices");
    }

    let plain = self::store();
    plain.import_json(file.to_string(), ImportMode::Replace).unwrap();
    assert_eq!(reload(&plain, &first).device, "ACME-LT-042");
    assert_eq!(device_history(&plain, &first).len(), 1);

    file_task(&mut file, &first.id)["device"] = json!(" acme-pc-007 ");
    file_task(&mut file, &second.id)["device"] = json!("ACME LT");
    file_task(&mut file, &third.id)["device"] = json!("A".repeat(64));
    let target = self::store();
    let summary = target.import_json(file.to_string(), ImportMode::Replace).unwrap();
    assert_eq!(summary.tasks, 3);
    assert_eq!(reload(&target, &first).device, "ACME-PC-007");
    assert_eq!(reload(&target, &second).device, "");
    assert_eq!(reload(&target, &third).device, "");
}

// Criterion 12, item 17.
#[test]
fn merging_an_older_file_keeps_the_device_and_a_new_file_clears_it() {
    let (store, _, item) = fixture();
    set(&store, &item, "ACME-LT-042");
    let mut old = exported(&store);
    old["version"] = json!(16);
    file_task(&mut old, &item.id).as_object_mut().unwrap().remove("device");
    old["history"] = json!([]);
    store.import_json(old.to_string(), ImportMode::Merge).unwrap();
    assert_eq!(reload(&store, &item).device, "ACME-LT-042");

    // An old file that happens to carry an empty or other device is still ignored.
    for device in ["", "ACME-PC-007"] {
        file_task(&mut old, &item.id)["device"] = json!(device);
        store.import_json(old.to_string(), ImportMode::Merge).unwrap();
        assert_eq!(reload(&store, &item).device, "ACME-LT-042");
    }

    let mut new = exported(&store);
    file_task(&mut new, &item.id)["device"] = json!("");
    file_task(&mut new, &item.id)["devices"] = json!([]);
    store.import_json(new.to_string(), ImportMode::Merge).unwrap();
    assert_eq!(reload(&store, &item).device, "");
}

// Interfaces: the three calls.
#[test]
fn the_three_calls_work_with_json_arguments() {
    let (store, _, item) = fixture();
    let saved = ffi::call(&store, "set_task_device", &json!({ "id": item.id, "device": "acme-lt-042" }));
    assert_eq!(saved["ok"]["device"], "ACME-LT-042", "{saved}");
    let listed = ffi::call(&store, "device_tasks", &json!({ "device": "acme-lt-042" }));
    assert_eq!((&listed["ok"]["open"], &listed["ok"]["done"]), (&json!(1), &json!(0)), "{listed}");
    assert_eq!(listed["ok"]["tasks"][0]["id"], item.id.as_str());
    for except in [json!(item.id), Value::Null] {
        let answer = ffi::call(&store, "device_tasks", &json!({ "device": "ACME-LT-042", "except": except }));
        let expected = usize::from(except.is_null());
        assert_eq!(answer["ok"]["tasks"].as_array().unwrap().len(), expected, "{answer}");
    }
    assert_eq!(ffi::call(&store, "device_names", &json!({})), json!({ "ok": ["ACME-LT-042"] }));
    let bad = ffi::call(&store, "set_task_device", &json!({ "id": item.id, "device": "ACME_LT" }));
    assert_eq!(bad["error"]["kind"], "invalid_input");
    let empty = ffi::call(&store, "device_tasks", &json!({ "device": "" }));
    assert_eq!(empty["error"]["kind"], "invalid_input");
}
