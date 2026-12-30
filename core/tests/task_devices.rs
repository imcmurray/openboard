//! Several device names on one task, through the public API.

use openboard_core::{
    CoreError, ImportMode, MAX_TASK_DEVICES, Project, ProjectStore, ReminderAction, TaskChange, TaskItem, TaskStatus,
    ffi,
};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Barrier};

const BAD_CHARACTERS: &str = "A device name can use only letters (A to Z), digits and hyphens.";
const TOO_LONG: &str = "A device name is at most 63 characters.";
const TOO_MANY: &str = "An item can have at most 50 devices.";
const CHANGED: &str = "changed again since";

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

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

fn numbered(range: std::ops::RangeInclusive<usize>) -> Vec<String> {
    range.map(|n| format!("ACME-{n}")).collect()
}

fn add(store: &ProjectStore, item: &TaskItem, names: &[&str]) -> TaskItem {
    store.add_task_devices(item.id.clone(), owned(names)).unwrap()
}

fn remove(store: &ProjectStore, item: &TaskItem, name: &str) -> TaskItem {
    store.remove_task_device(item.id.clone(), name.into()).unwrap()
}

fn set(store: &ProjectStore, item: &TaskItem, name: &str) -> TaskItem {
    store.set_task_device(item.id.clone(), name.into()).unwrap()
}

fn reload(store: &ProjectStore, item: &TaskItem) -> TaskItem {
    store.tasks(item.project_id.clone()).unwrap().into_iter().find(|t| t.id == item.id).unwrap()
}

fn history(store: &ProjectStore, item: &TaskItem) -> Vec<TaskChange> {
    store.task_history(item.id.clone()).unwrap()
}

fn device_history(store: &ProjectStore, item: &TaskItem) -> Vec<TaskChange> {
    history(store, item).into_iter().filter(|c| c.field == "device").collect()
}

/// (old, new) of the device entries, newest first.
fn pairs(store: &ProjectStore, item: &TaskItem) -> Vec<(String, String)> {
    device_history(store, item).into_iter().map(|c| (c.old_value, c.new_value)).collect()
}

fn pair(old: &str, new: &str) -> (String, String) {
    (old.into(), new.into())
}

/// The newest device entry with these values.
fn entry(store: &ProjectStore, item: &TaskItem, old: &str, new: &str) -> TaskChange {
    device_history(store, item).into_iter().find(|c| c.old_value == old && c.new_value == new).unwrap()
}

fn invalid_message<T: std::fmt::Debug>(result: Result<T, CoreError>) -> String {
    match result {
        Err(error @ CoreError::InvalidInput { .. }) => error.to_string(),
        other => panic!("expected invalid input, got {other:?}"),
    }
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("openboard-devices-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn database(&self) -> String {
        self.0.join("board.db").to_string_lossy().to_string()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// Criterion 1, item 21.
#[test]
fn a_store_with_the_single_column_migrates_every_value() {
    let folder = Folder::new("migrate");
    let path = folder.database();
    let (items, histories, other_project) = {
        let store = ProjectStore::open(path.clone()).unwrap();
        let project = store.create_project("Help Desk".into()).unwrap();
        let shut = store.create_project("Old Office".into()).unwrap();
        let open = task(&store, &project, TaskStatus::Todo, "open");
        store.set_task_assignee(open.id.clone(), "Sam Lee".into()).unwrap();
        let archived = task(&store, &project, TaskStatus::Done, "archived");
        store.archive_task(archived.id.clone()).unwrap();
        let hidden = task(&store, &shut, TaskStatus::Todo, "hidden");
        store.set_project_archived(shut.id.clone(), true).unwrap();
        let none = task(&store, &project, TaskStatus::Todo, "none");
        let archived = store.archived_tasks(project.id.clone()).unwrap().remove(0);
        let items = vec![reload(&store, &open), archived, reload(&store, &hidden), reload(&store, &none)];
        let histories: Vec<_> = items.iter().map(|i| history(&store, i)).collect();
        (items, histories, shut)
    };
    let old_values = ["ACME-LT-1", " acme-pc-2 ", "ACME-SR-3", ""];
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap();
        connection
            .execute_batch(
                "DROP TABLE task_device;
                 ALTER TABLE task ADD COLUMN device TEXT NOT NULL DEFAULT '';
                 CREATE INDEX task_by_device ON task (device) WHERE device != '';",
            )
            .unwrap();
        for (item, value) in items.iter().zip(old_values) {
            let changed = connection
                .execute("UPDATE task SET device = ?1 WHERE id = ?2", rusqlite::params![value, item.id])
                .unwrap();
            assert_eq!(changed, 1);
        }
        connection.pragma_update(None, "user_version", version - 1).unwrap();
    }

    let store = ProjectStore::open(path.clone()).unwrap();
    let mut after = store.tasks(items[0].project_id.clone()).unwrap();
    after.extend(store.archived_tasks(items[0].project_id.clone()).unwrap());
    after.extend(store.tasks(other_project.id.clone()).unwrap());
    let expected: [&[&str]; 4] = [&["ACME-LT-1"], &["ACME-PC-2"], &["ACME-SR-3"], &[]];
    for ((before, devices), old_history) in items.iter().zip(expected).zip(&histories) {
        let now = after.iter().find(|t| t.id == before.id).unwrap();
        let mut wanted = before.clone();
        wanted.devices = owned(devices);
        wanted.device = devices.first().map(|d| d.to_string()).unwrap_or_default();
        assert_eq!(now, &wanted, "{}", before.title);
        assert_eq!(&history(&store, before), old_history, "{}", before.title);
    }

    let connection = rusqlite::Connection::open(&path).unwrap();
    let count = |sql: &str| -> i64 { connection.query_row(sql, [], |row| row.get(0)).unwrap() };
    assert_eq!(count("SELECT COUNT(*) FROM task_device"), 3);
    assert_eq!(count("SELECT COUNT(*) FROM pragma_table_info('task') WHERE name = 'device'"), 0);
    assert_eq!(count("SELECT COUNT(*) FROM sqlite_master WHERE name = 'task_by_device'"), 0);
    assert_eq!(count("SELECT COUNT(*) FROM sqlite_master WHERE name = 'task_device_by_device'"), 1);
}

// Criterion 2, items 1 and 10.
#[test]
fn adding_and_removing_normalizes_and_records_one_entry_per_device() {
    let (store, _, item) = fixture();
    assert_eq!(MAX_TASK_DEVICES, 50);
    assert!(item.devices.is_empty());
    store.set_actor("Sam Lee");
    let saved = add(&store, &item, &["acme-lt-042", " ACME-PC-007 "]);
    assert_eq!(saved.devices, ["ACME-LT-042", "ACME-PC-007"]);
    assert_eq!(saved.device, "ACME-LT-042");
    assert_eq!(reload(&store, &item), saved);
    let entries = device_history(&store, &item);
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|e| e.actor == "Sam Lee" && e.old_value.is_empty()), "{entries:?}");
    let mut names: Vec<&str> = entries.iter().map(|e| e.new_value.as_str()).collect();
    names.sort();
    assert_eq!(names, ["ACME-LT-042", "ACME-PC-007"]);

    let saved = remove(&store, &item, "  acme-lt-042 ");
    assert_eq!(saved.devices, ["ACME-PC-007"]);
    assert_eq!(saved.device, "ACME-PC-007");
    assert_eq!(device_history(&store, &item).len(), 3);
    let newest = device_history(&store, &item).remove(0);
    assert_eq!((newest.old_value.as_str(), newest.new_value.as_str()), ("ACME-LT-042", ""));
    assert_eq!(newest.actor, "Sam Lee");

    // A removed name added again goes at the end.
    assert_eq!(add(&store, &item, &["ACME-LT-042", "ACME-AA-1"]).devices, ["ACME-PC-007", "ACME-LT-042", "ACME-AA-1"]);
}

// Criterion 3, items 1 and 3.
#[test]
fn repeats_empty_names_and_absent_removals_change_nothing() {
    let (store, _, item) = fixture();
    add(&store, &item, &["ACME-1"]);
    assert_eq!(add(&store, &item, &["acme-1", "acme-2", "ACME-2", "", "   "]).devices, ["ACME-1", "ACME-2"]);
    assert_eq!(device_history(&store, &item).len(), 2);
    let before = reload(&store, &item);
    let entries = history(&store, &item);
    for names in [&[][..], &["", "  "], &["acme-2", "ACME-1"]] {
        assert_eq!(add(&store, &item, names), before, "{names:?}");
    }
    assert_eq!(remove(&store, &item, "ACME-3"), before);
    for empty in ["", "   "] {
        let message = invalid_message(store.remove_task_device(item.id.clone(), empty.into()));
        assert!(message.contains("Name a device."), "{message}");
    }
    assert_eq!(history(&store, &item), entries);
}

// Criterion 4, item 2.
#[test]
fn an_invalid_name_refuses_the_whole_call_and_is_named() {
    let (store, _, item) = fixture();
    add(&store, &item, &["ACME-1"]);
    let before = reload(&store, &item);
    let entries = history(&store, &item);
    let long = "A".repeat(64);
    for (bad, rule) in [("ACME_LT", BAD_CHARACTERS), ("ACME LT", BAD_CHARACTERS), (long.as_str(), TOO_LONG)] {
        for names in [[bad, "ACME-2", "ACME-3"], ["ACME-2", bad, "ACME-3"], ["ACME-2", "ACME-3", bad]] {
            let message = invalid_message(store.add_task_devices(item.id.clone(), owned(&names)));
            assert!(message.contains(bad) && message.contains(rule), "{message}");
        }
    }
    assert_eq!(reload(&store, &item), before);
    assert_eq!(history(&store, &item), entries);
}

// Criterion 5, item 2.
#[test]
fn a_task_holds_exactly_fifty_devices() {
    let (store, _, item) = fixture();
    let first_49 = numbered(1..=49);
    store.add_task_devices(item.id.clone(), first_49.clone()).unwrap();
    let entries = history(&store, &item);
    let message = invalid_message(store.add_task_devices(item.id.clone(), numbered(50..=51)));
    assert!(message.contains(TOO_MANY), "{message}");
    assert_eq!(reload(&store, &item).devices, first_49);
    assert_eq!(history(&store, &item), entries);

    // Repeats don't count towards the limit.
    let full = store.add_task_devices(item.id.clone(), owned(&["acme-1", "ACME-50", "acme-50"])).unwrap();
    assert_eq!(full.devices, numbered(1..=50));
    assert_eq!(add(&store, &item, &["ACME-7", ""]).devices, numbered(1..=50));
    let message = invalid_message(store.add_task_devices(item.id.clone(), owned(&["ACME-51"])));
    assert!(message.contains(TOO_MANY), "{message}");

    // Replacing the first one keeps the count, so it is allowed.
    let replaced = set(&store, &item, "ACME-NEW");
    assert_eq!(replaced.devices.len(), 50);
    assert_eq!(replaced.device, "ACME-NEW");

    let other_store = self::store();
    let project = other_store.create_project("Help Desk".into()).unwrap();
    let fresh = task(&other_store, &project, TaskStatus::Todo, "fresh");
    let message = invalid_message(other_store.add_task_devices(fresh.id.clone(), numbered(1..=51)));
    assert!(message.contains(TOO_MANY), "{message}");
    assert!(reload(&other_store, &fresh).devices.is_empty());
}

// Item 4.
#[test]
fn a_missing_task_is_not_found_by_all_three_writers() {
    let store = store();
    for result in [
        store.add_task_devices("missing".into(), owned(&["ACME-1"])),
        store.remove_task_device("missing".into(), "ACME-1".into()),
        store.set_task_device("missing".into(), "ACME-1".into()),
    ] {
        assert!(matches!(result, Err(CoreError::NotFound { .. })), "{result:?}");
    }
}

// Criterion 6, item 7.
#[test]
fn saves_from_clients_keep_all_three_devices() {
    let (store, _, item) = fixture();
    let three = ["ACME-LT-1", "ACME-PC-2", "ACME-SR-3"];
    add(&store, &item, &three);
    let variants: [(Option<Value>, Option<Value>); 4] = [
        (None, None),
        (Some(json!("")), Some(json!([]))),
        (Some(json!("ACME-OLD-1")), Some(json!(["ACME-OLD-1", "ACME-OLD-2"]))),
        (Some(json!("bad name")), Some(json!(["bad name"]))),
    ];
    for (index, (device, devices)) in variants.into_iter().enumerate() {
        let change = |mut value: Value, title: &str| {
            value["title"] = json!(title);
            let object = value.as_object_mut().unwrap();
            for (key, sent) in [("device", &device), ("devices", &devices)] {
                match sent {
                    Some(sent) => object.insert(key.into(), sent.clone()),
                    None => object.remove(key),
                };
            }
            value
        };
        let title = format!("Title {index}");
        let sent = change(json!(reload(&store, &item)), &title);
        let answer = ffi::call(&store, "update_task", &json!({ "task": sent }));
        assert_eq!(answer["ok"]["title"], title.as_str(), "{answer}");
        assert_eq!(answer["ok"]["devices"], json!(three), "{answer}");
        assert_eq!(answer["ok"]["device"], "ACME-LT-1");

        let title = format!("Patched {index}");
        let base = json!(reload(&store, &item));
        let edited = change(base.clone(), &title);
        let answer = ffi::call(&store, "update_task_from", &json!({ "base": base, "task": edited }));
        assert_eq!(answer["ok"]["title"], title.as_str(), "{answer}");
        assert_eq!(answer["ok"]["devices"], json!(three), "{answer}");
    }
    assert_eq!(reload(&store, &item).devices, three);
    assert_eq!(device_history(&store, &item).len(), 3);
}

// Criterion 7, item 5.
#[test]
fn setting_the_single_device_touches_only_the_first() {
    let start = |names: &[&str]| {
        let (store, _, item) = fixture();
        add(&store, &item, names);
        let count = device_history(&store, &item).len();
        (store, item, count)
    };
    let three = ["ACME-LT-1", "ACME-PC-2", "ACME-SR-3"];
    let added = |store: &ProjectStore, item: &TaskItem, count: usize| {
        let all = pairs(store, item);
        all[..all.len() - count].to_vec()
    };

    let (store, item, count) = start(&three);
    assert_eq!(set(&store, &item, " acme-lt-1 ").devices, three);
    assert!(added(&store, &item, count).is_empty());

    assert_eq!(set(&store, &item, "ACME-NB-9").devices, ["ACME-NB-9", "ACME-PC-2", "ACME-SR-3"]);
    assert_eq!(added(&store, &item, count), [pair("ACME-LT-1", "ACME-NB-9")]);

    let (store, item, count) = start(&three);
    assert_eq!(set(&store, &item, "acme-sr-3").devices, ["ACME-PC-2", "ACME-SR-3"]);
    assert_eq!(added(&store, &item, count), [pair("ACME-LT-1", "")]);

    let (store, item, count) = start(&three);
    let saved = set(&store, &item, "  ");
    assert_eq!(saved.devices, ["ACME-PC-2", "ACME-SR-3"]);
    assert_eq!(saved.device, "ACME-PC-2");
    assert_eq!(added(&store, &item, count), [pair("ACME-LT-1", "")]);

    let (store, item, _) = start(&[]);
    assert!(set(&store, &item, "").devices.is_empty());
    assert!(device_history(&store, &item).is_empty());
    assert_eq!(set(&store, &item, "acme-1").devices, ["ACME-1"]);
    assert_eq!(pairs(&store, &item), [pair("", "ACME-1")]);
}

// Criterion 8, items 8 and 9.
#[test]
fn all_devices_survive_moves_archive_restore_and_a_reminder_copy() {
    let (store, project, item) = fixture();
    // Not alphabetical, so a sort by name would show.
    let three = ["ACME-SR-3", "ACME-LT-1", "ACME-PC-2"];
    add(&store, &item, &three);
    let done = lane(&store, &project, TaskStatus::Done);
    assert_eq!(store.move_task(item.id.clone(), done, 0).unwrap().devices, three);
    assert_eq!(store.set_task_status(item.id.clone(), TaskStatus::Doing).unwrap().devices, three);
    assert_eq!(store.archive_task(item.id.clone()).unwrap().devices, three);
    assert_eq!(store.archived_tasks(project.id.clone()).unwrap()[0].devices, three);
    assert_eq!(store.restore_task(item.id.clone()).unwrap().devices, three);
    let other = store.create_project("Servers".into()).unwrap();
    let moved = store.move_task_to_project(item.id.clone(), other.id.clone()).unwrap();
    assert_eq!(moved.devices, three);
    assert_eq!(reload(&store, &moved).devices, three);
    assert_eq!(store.search_tasks("acme-pc-2".into(), 10).unwrap()[0].devices, three);
    assert_eq!(store.device_tasks("ACME-PC-2".into(), None).unwrap().tasks[0].devices, three);

    store
        .set_reminder(item.id.clone(), "2020-01-31".into(), "Sam Lee".into(), "".into(), ReminderAction::Copy, 0)
        .unwrap();
    let fired = store.fire_reminders("2020-03-01".into(), false).unwrap();
    let new_id = fired[0].new_task_id.clone().unwrap();
    let copy = store.tasks(other.id).unwrap().into_iter().find(|t| t.id == new_id).unwrap();
    assert_eq!(copy.devices, three);
    assert_eq!(copy.device, "ACME-SR-3");
}

// Item 8: deleting a task deletes its rows.
#[test]
fn deleting_a_task_or_project_deletes_its_device_rows() {
    let folder = Folder::new("delete");
    let path = folder.database();
    let store = ProjectStore::open(path.clone()).unwrap();
    let project = store.create_project("Help Desk".into()).unwrap();
    let first = task(&store, &project, TaskStatus::Todo, "first");
    let second = task(&store, &project, TaskStatus::Todo, "second");
    add(&store, &first, &["ACME-1", "ACME-2"]);
    add(&store, &second, &["ACME-3"]);
    let rows = || -> i64 {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection.query_row("SELECT COUNT(*) FROM task_device", [], |row| row.get(0)).unwrap()
    };
    assert_eq!(rows(), 3);
    store.delete_task(first.id.clone()).unwrap();
    assert_eq!(rows(), 1);
    store.delete_project(project.id.clone()).unwrap();
    assert_eq!(rows(), 0);
}

// Item 6: two people adding at once, each through their own connection.
#[test]
fn concurrent_adds_from_two_connections_keep_both() {
    let folder = Folder::new("concurrent");
    let path = folder.database();
    let first = ProjectStore::open(path.clone()).unwrap();
    let second = ProjectStore::open(path).unwrap();
    let project = first.create_project("Help Desk".into()).unwrap();
    let item = task(&first, &project, TaskStatus::Todo, "shared");
    let barrier = Arc::new(Barrier::new(2));
    let workers: Vec<_> = [(first.clone(), "ACME-A"), (second, "ACME-B")]
        .into_iter()
        .map(|(store, prefix)| {
            let (barrier, id) = (barrier.clone(), item.id.clone());
            std::thread::spawn(move || {
                barrier.wait();
                (0..20)
                    .map(|n| store.add_task_devices(id.clone(), vec![format!("{prefix}-{n}")]).map(|_| ()))
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    for worker in workers {
        for result in worker.join().unwrap() {
            result.unwrap();
        }
    }
    assert_eq!(reload(&first, &item).devices.len(), 40);
    assert_eq!(device_history(&first, &item).len(), 40);
}

// Criterion 9, items 10 and 11.
#[test]
fn undo_works_on_the_names_in_the_entry() {
    let (store, _, item) = fixture();
    add(&store, &item, &["ACME-1", "ACME-2", "ACME-3"]);
    let added_2 = entry(&store, &item, "", "ACME-2");
    let saved = store.revert_change(item.id.clone(), added_2.seq).unwrap();
    assert_eq!(saved.devices, ["ACME-1", "ACME-3"]);
    assert_eq!(pairs(&store, &item)[0], pair("ACME-2", ""));
    // The added name is already gone.
    let message = invalid_message(store.revert_change(item.id.clone(), added_2.seq));
    assert!(message.contains(CHANGED), "{message}");

    remove(&store, &item, "ACME-1");
    let removed_1 = entry(&store, &item, "ACME-1", "");
    add(&store, &item, &["ACME-4"]);
    let saved = store.revert_change(item.id.clone(), removed_1.seq).unwrap();
    assert_eq!(saved.devices, ["ACME-3", "ACME-4", "ACME-1"]);
    assert_eq!(pairs(&store, &item)[0], pair("", "ACME-1"));
    let count = device_history(&store, &item).len();
    // The removed one is already back.
    let message = invalid_message(store.revert_change(item.id.clone(), removed_1.seq));
    assert!(message.contains(CHANGED), "{message}");
    assert_eq!(reload(&store, &item).devices, ["ACME-3", "ACME-4", "ACME-1"]);
    assert_eq!(device_history(&store, &item).len(), count);
}

// Item 11: a replacement goes back in place.
#[test]
fn undo_of_a_replacement_puts_the_old_name_back_in_place() {
    let (store, _, item) = fixture();
    add(&store, &item, &["ACME-1", "ACME-2"]);
    set(&store, &item, "ACME-9");
    let replaced = entry(&store, &item, "ACME-1", "ACME-9");
    add(&store, &item, &["ACME-3"]);
    let saved = store.revert_change(item.id.clone(), replaced.seq).unwrap();
    assert_eq!(saved.devices, ["ACME-1", "ACME-2", "ACME-3"]);
    assert_eq!(pairs(&store, &item)[0], pair("ACME-9", "ACME-1"));

    // The old name is on the task again while the new one is too.
    set(&store, &item, "ACME-8");
    let replaced = entry(&store, &item, "ACME-1", "ACME-8");
    add(&store, &item, &["ACME-1"]);
    let message = invalid_message(store.revert_change(item.id.clone(), replaced.seq));
    assert!(message.contains(CHANGED), "{message}");
    assert_eq!(reload(&store, &item).devices, ["ACME-8", "ACME-2", "ACME-3", "ACME-1"]);
}

// Item 11: the limit applies to undo.
#[test]
fn undoing_a_removal_on_a_full_task_is_refused_with_the_limit() {
    let (store, _, item) = fixture();
    store.add_task_devices(item.id.clone(), numbered(1..=50)).unwrap();
    remove(&store, &item, "ACME-1");
    let removed = entry(&store, &item, "ACME-1", "");
    add(&store, &item, &["ACME-51"]);
    let before = reload(&store, &item);
    let message = invalid_message(store.revert_change(item.id.clone(), removed.seq));
    assert!(message.contains(TOO_MANY), "{message}");
    assert_eq!(reload(&store, &item), before);
}

// Criterion 10, item 13.
#[test]
fn search_looks_at_every_device() {
    let (store, project, item) = fixture();
    let in_title = task(&store, &project, TaskStatus::Todo, "Order a dock for acme-pc-007");
    add(&store, &item, &["ACME-LT-042", "ACME-PC-007"]);
    let found_ids = |query: &str| -> Vec<String> {
        store.search_tasks(query.into(), 10).unwrap().into_iter().map(|t| t.id).collect()
    };
    let both = [item.id.clone(), in_title.id.clone()];
    assert_eq!(found_ids("ACME-PC-007"), both, "an exact second device ranks first");
    assert_eq!(found_ids("pc-007").iter().filter(|id| **id == item.id).count(), 1);
    // Both devices contain it; the task still appears once.
    assert_eq!(found_ids("acme").iter().filter(|id| **id == item.id).count(), 1);
    // Different words may match different devices.
    assert_eq!(found_ids("lt-042 pc-007"), std::slice::from_ref(&item.id));

    remove(&store, &item, "ACME-PC-007");
    assert_eq!(found_ids("ACME-PC-007"), std::slice::from_ref(&in_title.id));
    assert_eq!(found_ids("pc-007"), [in_title.id]);
}

// Criterion 11, items 14 and 15.
#[test]
fn lists_and_names_include_second_and_later_devices_once() {
    let (store, project, item) = fixture();
    let shut = store.create_project("Old Office".into()).unwrap();
    let done = task(&store, &project, TaskStatus::Done, "done");
    let archived = task(&store, &project, TaskStatus::Todo, "archived");
    let hidden = task(&store, &shut, TaskStatus::Todo, "hidden");
    add(&store, &item, &["ACME-LT-1", "ACME-PC-2"]);
    add(&store, &done, &["ACME-SR-3", "ACME-PC-2"]);
    add(&store, &archived, &["ACME-LT-1", "ACME-ARCHIVED"]);
    add(&store, &hidden, &["ACME-LT-1", "ACME-SHUT"]);
    store.archive_task(archived.id.clone()).unwrap();
    store.set_project_archived(shut.id.clone(), true).unwrap();

    for (name, open, closed) in [("ACME-LT-1", 1, 0), ("acme-pc-2", 1, 1), ("ACME-SR-3", 0, 1), ("ACME-SHUT", 0, 0)] {
        let listed = store.device_tasks(name.into(), None).unwrap();
        assert_eq!((listed.open, listed.done), (open, closed), "{name}");
        assert_eq!(listed.tasks.len(), (open + closed) as usize, "{name}");
    }
    let rest = store.device_tasks("ACME-PC-2".into(), Some(item.id.clone())).unwrap();
    assert_eq!((rest.open, rest.done, rest.tasks.len()), (0, 1, 1));
    assert_eq!(rest.tasks[0].devices, ["ACME-SR-3", "ACME-PC-2"]);
    assert_eq!(store.device_names().unwrap(), ["ACME-LT-1", "ACME-PC-2", "ACME-SR-3"]);
}

fn exported(store: &ProjectStore) -> Value {
    serde_json::from_str(&store.export_json().unwrap()).unwrap()
}

fn file_task<'a>(file: &'a mut Value, id: &str) -> &'a mut Value {
    file["tasks"].as_array_mut().unwrap().iter_mut().find(|t| t["id"] == id).unwrap()
}

// Criterion 12, items 16 and 20.
#[test]
fn full_and_project_exports_round_trip_the_lists_in_order() {
    let (store, project, item) = fixture();
    let second = task(&store, &project, TaskStatus::Done, "second");
    let three = ["ACME-SR-3", "ACME-LT-1", "ACME-PC-2"];
    add(&store, &item, &three);
    let mine: Value = serde_json::from_str(&store.export_project_json(project.id.clone()).unwrap()).unwrap();
    for mut file in [exported(&store), mine] {
        assert_eq!(file["version"], 18);
        assert_eq!(file_task(&mut file, &item.id)["devices"], json!(three));
        assert_eq!(file_task(&mut file, &item.id)["device"], "ACME-SR-3");
        assert_eq!(file_task(&mut file, &second.id)["devices"], json!([]));
        assert_eq!(file_task(&mut file, &second.id)["device"], "");
        for mode in [ImportMode::Replace, ImportMode::Merge] {
            let target = self::store();
            target.import_json(file.to_string(), mode).unwrap();
            assert_eq!(reload(&target, &item).devices, three);
            assert!(reload(&target, &second).devices.is_empty());
            assert_eq!(pairs(&target, &item), pairs(&store, &item), "import adds no device History");
        }
    }
    // Replace over a store that has other rows leaves none of them.
    let file = exported(&store);
    add(&store, &item, &["ACME-LATER"]);
    add(&store, &second, &["ACME-LATER"]);
    store.import_json(file.to_string(), ImportMode::Replace).unwrap();
    assert_eq!(reload(&store, &item).devices, three);
    assert!(reload(&store, &second).devices.is_empty());
}

// Criterion 13, item 17.
#[test]
fn a_version_18_file_replaces_the_list_and_cleans_it() {
    let (store, _, item) = fixture();
    add(&store, &item, &["ACME-1", "ACME-2"]);
    let file = exported(&store);
    let merge = |device: Option<&str>, devices: Option<Value>| {
        let mut file = file.clone();
        let target = file_task(&mut file, &item.id).as_object_mut().unwrap();
        target.remove("device");
        target.remove("devices");
        if let Some(device) = device {
            target.insert("device".into(), json!(device));
        }
        if let Some(devices) = devices {
            target.insert("devices".into(), devices);
        }
        let entries = device_history(&store, &item).len();
        store.import_json(file.to_string(), ImportMode::Merge).unwrap();
        assert_eq!(device_history(&store, &item).len(), entries, "import adds no device History");
        reload(&store, &item).devices
    };
    assert_eq!(merge(Some("ACME-8"), Some(json!(["ACME-9", "ACME-8"]))), ["ACME-9", "ACME-8"]);
    assert!(merge(Some(""), Some(json!([]))).is_empty());
    assert_eq!(
        merge(None, Some(json!([" acme-1 ", "bad name", "ACME-1", "", "A".repeat(64), "ACME-2"]))),
        ["ACME-1", "ACME-2"]
    );
    let many: Vec<String> = ["bad_one".to_string()].into_iter().chain(numbered(1..=60)).collect();
    assert_eq!(merge(None, Some(json!(many))), numbered(1..=50));
    assert_eq!(merge(Some("acme-7"), None), ["ACME-7"]);
    assert_eq!(merge(Some("ACME-6"), Some(json!([]))), ["ACME-6"]);
    assert!(merge(Some("bad name"), None).is_empty());
}

// Criterion 14, items 18 and 19.
#[test]
fn older_files_add_or_leave_devices_but_never_remove() {
    let (store, _, item) = fixture();
    add(&store, &item, &["ACME-1", "ACME-2"]);
    let file = exported(&store);
    let older = |version: u32, device: &str| {
        let mut file = file.clone();
        file["version"] = json!(version);
        file["history"] = json!([]);
        let target = file_task(&mut file, &item.id);
        target["device"] = json!(device);
        // Not part of these versions, so it must not be read.
        target["devices"] = json!(["ACME-IGNORED"]);
        file.to_string()
    };
    let entries = device_history(&store, &item).len();
    for (device, expected) in [
        ("", &["ACME-1", "ACME-2"][..]),
        ("bad name", &["ACME-1", "ACME-2"]),
        ("acme-2", &["ACME-1", "ACME-2"]),
        ("acme-3", &["ACME-1", "ACME-2", "ACME-3"]),
    ] {
        store.import_json(older(17, device), ImportMode::Merge).unwrap();
        assert_eq!(reload(&store, &item).devices, expected, "{device:?}");
    }
    for device in ["", "ACME-16"] {
        store.import_json(older(16, device), ImportMode::Merge).unwrap();
        assert_eq!(reload(&store, &item).devices, ["ACME-1", "ACME-2", "ACME-3"]);
    }
    assert_eq!(device_history(&store, &item).len(), entries);

    for (version, device, expected) in
        [(17, "acme-5", &["ACME-5"][..]), (17, "", &[]), (17, "bad name", &[]), (16, "ACME-5", &[])]
    {
        let target = self::store();
        target.import_json(older(version, device), ImportMode::Merge).unwrap();
        assert_eq!(reload(&target, &item).devices, expected, "{version} {device:?}");
    }

    // No room on a full task.
    store.add_task_devices(item.id.clone(), numbered(10..=56)).unwrap();
    let full = reload(&store, &item).devices;
    assert_eq!(full.len(), 50);
    store.import_json(older(17, "ACME-EXTRA"), ImportMode::Merge).unwrap();
    assert_eq!(reload(&store, &item).devices, full);
}

// Criterion 15.
#[test]
fn ffi_answers_the_three_writing_calls() {
    let (store, _, item) = fixture();
    let answer = ffi::call(&store, "add_task_devices", &json!({ "id": item.id, "devices": ["acme-1", "ACME-2"] }));
    assert_eq!(answer["ok"]["devices"], json!(["ACME-1", "ACME-2"]), "{answer}");
    assert_eq!(answer["ok"]["device"], "ACME-1");
    let answer = ffi::call(&store, "remove_task_device", &json!({ "id": item.id, "device": "acme-1" }));
    assert_eq!(answer["ok"]["devices"], json!(["ACME-2"]), "{answer}");
    assert_eq!(answer["ok"]["device"], "ACME-2");
    let answer = ffi::call(&store, "set_task_device", &json!({ "id": item.id, "device": "acme-3" }));
    assert_eq!(answer["ok"]["devices"], json!(["ACME-3"]), "{answer}");

    for (method, bad, missing) in [
        (
            "add_task_devices",
            json!({ "id": item.id, "devices": ["ACME_X"] }),
            json!({ "id": "no", "devices": ["ACME-1"] }),
        ),
        ("remove_task_device", json!({ "id": item.id, "device": "ACME_X" }), json!({ "id": "no", "device": "ACME-1" })),
        ("set_task_device", json!({ "id": item.id, "device": "ACME_X" }), json!({ "id": "no", "device": "ACME-1" })),
    ] {
        let answer = ffi::call(&store, method, &bad);
        assert_eq!(answer["error"]["kind"], "invalid_input", "{method}: {answer}");
        let answer = ffi::call(&store, method, &missing);
        assert_eq!(answer["error"]["kind"], "not_found", "{method}: {answer}");
    }
    assert_eq!(reload(&store, &item).devices, ["ACME-3"]);
}
