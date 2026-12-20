//! Archiving hides a task's pin instead of deleting it, through the public API only.

use openboard_core::{ImportMode, Pin, PinKind, Project, ProjectStore, TaskItem, TaskStatus};
use std::sync::Arc;

fn setup() -> (Arc<ProjectStore>, Project) {
    let store = ProjectStore::open(":memory:".into()).unwrap();
    let project = store.create_project("Website".into()).unwrap();
    (store, project)
}

fn pinned_tasks(store: &ProjectStore, project: &Project, titles: &[&str]) -> Vec<(TaskItem, Pin)> {
    let todo = store.lanes(project.id.clone()).unwrap().into_iter().find(|l| l.status == TaskStatus::Todo).unwrap();
    titles
        .iter()
        .map(|title| {
            let task = store.create_task(todo.id.clone(), (*title).into(), false).unwrap();
            let pin = store.pin_item(PinKind::Task, task.id.clone()).unwrap();
            (task, pin)
        })
        .collect()
}

fn item_ids(pins: Vec<Pin>) -> Vec<String> {
    pins.into_iter().map(|pin| pin.item_id).collect()
}

#[test]
fn archiving_hides_a_pin_and_restoring_brings_it_back() {
    let (store, project) = setup();
    let pid = project.id.clone();
    let tasks = pinned_tasks(&store, &project, &["A", "T", "B"]);
    let (a, t, b) = (&tasks[0], &tasks[1], &tasks[2]);
    let cycle = store.create_cycle(pid.clone(), "S".into(), "2026-12-01".into(), "2026-12-14".into()).unwrap();
    let module = store.create_module(pid.clone(), "M".into(), String::new()).unwrap();
    store.pin_item(PinKind::Cycle, cycle.id.clone()).unwrap();
    store.pin_item(PinKind::Module, module.id.clone()).unwrap();
    let before = store.pins(pid.clone()).unwrap();
    assert_eq!(before.len(), 5);
    let history_before = store.task_history(t.0.id.clone()).unwrap().len();

    store.archive_task(t.0.id.clone()).unwrap();
    let hidden = store.pins(pid.clone()).unwrap();
    assert_eq!(item_ids(hidden.clone()), [a.0.id.clone(), b.0.id.clone(), cycle.id.clone(), module.id.clone()]);
    assert_eq!(store.pin_item(PinKind::Task, t.0.id.clone()).unwrap().id, t.1.id);
    assert_eq!(store.pins(pid.clone()).unwrap(), hidden);

    store.restore_task(t.0.id.clone()).unwrap();
    assert_eq!(store.pins(pid.clone()).unwrap(), before);
    let restored = before.iter().find(|p| p.item_id == t.0.id).unwrap();
    assert_eq!((restored.id.clone(), restored.sort_order), (t.1.id.clone(), t.1.sort_order));

    let fields: Vec<String> = store.task_history(t.0.id.clone()).unwrap().into_iter().map(|c| c.field).collect();
    assert_eq!(fields.len(), history_before + 2);
    assert_eq!(&fields[..2], ["restored", "archived"]);
}

#[test]
fn archived_pin_keeps_middle_position() {
    let (store, project) = setup();
    let tasks = pinned_tasks(&store, &project, &["A", "T", "B"]);
    store.archive_task(tasks[1].0.id.clone()).unwrap();
    store.restore_task(tasks[1].0.id.clone()).unwrap();
    let ids: Vec<String> = tasks.iter().map(|t| t.0.id.clone()).collect();
    assert_eq!(item_ids(store.pins(project.id.clone()).unwrap()), ids);
}

#[test]
fn a_new_pin_goes_after_a_hidden_one() {
    let (store, project) = setup();
    let pid = project.id.clone();
    let tasks = pinned_tasks(&store, &project, &["A", "T"]);
    let t = &tasks[1];
    store.archive_task(t.0.id.clone()).unwrap();
    let module = store.create_module(pid.clone(), "M".into(), String::new()).unwrap();
    let new = store.pin_item(PinKind::Module, module.id.clone()).unwrap();
    assert!(new.sort_order > t.1.sort_order);
    store.restore_task(t.0.id.clone()).unwrap();
    assert_eq!(item_ids(store.pins(pid).unwrap()), [tasks[0].0.id.clone(), t.0.id.clone(), module.id.clone()]);
}

#[test]
fn moving_a_pin_with_a_hidden_pin_present_keeps_orders_distinct() {
    let (store, project) = setup();
    let pid = project.id.clone();
    let tasks = pinned_tasks(&store, &project, &["A", "T", "B"]);
    let (a, t, b) = (&tasks[0], &tasks[1], &tasks[2]);
    store.archive_task(t.0.id.clone()).unwrap();

    let moved = store.move_pin(b.1.id.clone(), 0).unwrap();
    assert_eq!(item_ids(moved), [b.0.id.clone(), a.0.id.clone()]);
    store.restore_task(t.0.id.clone()).unwrap();
    let all = store.pins(pid).unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].item_id, b.0.id);
    let mut orders: Vec<i64> = all.iter().map(|p| p.sort_order).collect();
    orders.sort();
    orders.dedup();
    assert_eq!(orders.len(), 3);
}

#[test]
fn unpin_and_delete_still_remove_a_pin() {
    let (store, project) = setup();
    let pid = project.id.clone();
    let tasks = pinned_tasks(&store, &project, &["live", "archived", "gone", "gone archived"]);

    store.unpin_item(PinKind::Task, tasks[0].0.id.clone()).unwrap();
    store.unpin_item(PinKind::Task, tasks[0].0.id.clone()).unwrap();
    assert!(!item_ids(store.pins(pid.clone()).unwrap()).contains(&tasks[0].0.id));

    store.archive_task(tasks[1].0.id.clone()).unwrap();
    store.unpin_item(PinKind::Task, tasks[1].0.id.clone()).unwrap();
    store.restore_task(tasks[1].0.id.clone()).unwrap();
    assert!(!item_ids(store.pins(pid.clone()).unwrap()).contains(&tasks[1].0.id));

    store.delete_task(tasks[2].0.id.clone()).unwrap();
    store.archive_task(tasks[3].0.id.clone()).unwrap();
    store.delete_task(tasks[3].0.id.clone()).unwrap();
    assert!(store.pins(pid).unwrap().is_empty());
    let json = store.export_json().unwrap();
    for (task, pin) in &tasks {
        assert!(!json.contains(&pin.id), "pin of {} still exported", task.title);
    }
}

#[test]
fn export_keeps_a_hidden_pin_and_import_restores_it_hidden() {
    let (store, project) = setup();
    let pid = project.id.clone();
    let tasks = pinned_tasks(&store, &project, &["A", "T", "B"]);
    let before = store.pins(pid.clone()).unwrap();
    store.archive_task(tasks[1].0.id.clone()).unwrap();
    let json = store.export_json().unwrap();
    assert!(json.contains(&tasks[1].1.id));

    let copy = ProjectStore::open(":memory:".into()).unwrap();
    copy.import_json(json, ImportMode::Replace).unwrap();
    assert_eq!(item_ids(copy.pins(pid.clone()).unwrap()), [tasks[0].0.id.clone(), tasks[2].0.id.clone()]);
    copy.restore_task(tasks[1].0.id.clone()).unwrap();
    assert_eq!(copy.pins(pid).unwrap(), before);
}
