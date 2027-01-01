//! What the Team page's `team_tasks` returns, through the public API only.

use openboard_core::{ImportMode, ProjectStore, TaskItem};
use std::sync::Arc;

const SINCE: i64 = 1_000_000;

/// Two projects, listed second first in the file, with tasks out of their stored order.
fn store() -> Arc<ProjectStore> {
    let json = r#"{
        "format": "openboard", "version": 1, "exported_at": 1,
        "projects": [
            {"id": "p2", "name": "Second", "sort_order": 2, "created_at": 1},
            {"id": "p1", "name": "First", "sort_order": 1, "created_at": 2}
        ],
        "tasks": [
            {"id": "other", "project_id": "p2", "title": "Other", "status": "todo", "priority": "none",
             "sort_order": 1, "created_at": 1},
            {"id": "doing", "project_id": "p1", "title": "Doing", "status": "doing", "priority": "none",
             "sort_order": 3, "created_at": 1},
            {"id": "todo", "project_id": "p1", "title": "To do", "status": "todo", "priority": "none",
             "sort_order": 2, "created_at": 1},
            {"id": "backlog", "project_id": "p1", "title": "Backlog", "status": "backlog", "priority": "none",
             "sort_order": 1, "created_at": 1},
            {"id": "edge", "project_id": "p1", "title": "Edge", "status": "done", "priority": "none",
             "sort_order": 4, "created_at": 1, "completed_at": 1000000},
            {"id": "early", "project_id": "p1", "title": "Early", "status": "done", "priority": "none",
             "sort_order": 5, "created_at": 1, "completed_at": 999999},
            {"id": "unstamped", "project_id": "p1", "title": "Unstamped", "status": "done", "priority": "none",
             "sort_order": 6, "created_at": 1}
        ]
    }"#;
    let store = ProjectStore::open(":memory:".into()).unwrap();
    store.import_json(json.into(), ImportMode::Replace).unwrap();
    store
}

fn ids(tasks: Vec<TaskItem>) -> Vec<String> {
    tasks.into_iter().map(|task| task.id).collect()
}

#[test]
fn should_list_open_items_and_those_done_since_in_project_then_item_order() {
    let store = store();

    let listed = ids(store.team_tasks(SINCE).unwrap());

    assert_eq!(listed, ["backlog", "todo", "doing", "edge", "other"]);
}

#[test]
fn should_follow_the_order_of_moved_projects() {
    let store = store();
    store.move_project("p2".into(), 0).unwrap();

    let listed = ids(store.team_tasks(SINCE).unwrap());

    assert_eq!(listed, ["other", "backlog", "todo", "doing", "edge"]);
}

#[test]
fn should_leave_out_archived_items_and_archived_projects() {
    let store = store();
    store.archive_task("todo".into()).unwrap();
    store.archive_task("edge".into()).unwrap();
    store.set_project_archived("p2".into(), true).unwrap();

    let listed = ids(store.team_tasks(SINCE).unwrap());

    assert_eq!(listed, ["backlog", "doing"]);
}
