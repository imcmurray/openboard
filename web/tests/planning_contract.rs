//! Checks of the project tabs and Archived page spec (acceptance criteria 1–13) through the public
//! API. `cargo test --lib` skips this file; run it with `cargo test --test planning_contract`.

use openboard_web::address::{self, Address, Tab};
use openboard_web::model::{Module, Status, Task};
use openboard_web::planning::{self, Progress, Stats};
use serde_json::{Value, json};

const EVERY_TAB: [Tab; 5] = [Tab::Overview, Tab::Board, Tab::Modules, Tab::Labels, Tab::Archived];

fn task(number: i64, fields: Value) -> Task {
    let mut task = json!({
        "id": format!("t{number}"), "project_id": "p1", "lane_id": "l1", "number": number,
        "title": format!("Task {number}"), "status": "todo", "priority": "none", "due_date": null,
        "sort_order": number, "created_at": 1_700_000_000_000_i64, "kind": "task",
    });
    for (name, value) in fields.as_object().expect("fields are an object") {
        task[name] = value.clone();
    }
    serde_json::from_value(task).expect("a task as the core writes it")
}

fn numbers(tasks: &[Task]) -> Vec<i64> {
    tasks.iter().map(|task| task.data.number).collect()
}

fn project(key: &str, tab: Tab) -> Address {
    Address::Project { key: key.to_string(), tab }
}

// Criterion 1

#[test]
fn should_read_the_addresses_the_spec_lists() {
    let cases = [
        ("#OB", project("OB", Tab::Board)),
        ("OB", project("OB", Tab::Board)),
        ("#ob/overview", project("OB", Tab::Overview)),
        ("#OB/Overview", project("OB", Tab::Overview)),
        ("#OB/modules", project("OB", Tab::Modules)),
        ("#OB/labels", project("OB", Tab::Labels)),
        ("#OB/archived", project("OB", Tab::Archived)),
        ("#OB/", project("OB", Tab::Board)),
        ("#OB/unknown", project("OB", Tab::Board)),
        ("", Address::Home),
        ("#", Address::Home),
        ("#/modules", Address::Home),
        ("#me", Address::MyWork),
        ("#team", Address::Team),
        ("#org", Address::Organization),
        ("#ME", project("ME", Tab::Board)),
    ];
    for (hash, expected) in cases {
        assert_eq!(address::parse(hash), expected, "parsing {hash:?}");
    }
}

#[test]
fn should_trim_and_ignore_trailing_slashes_and_keep_me_and_team_case_sensitive() {
    assert_eq!(address::parse("#OB/modules/"), project("OB", Tab::Modules));
    assert_eq!(address::parse("#OB/labels//"), project("OB", Tab::Labels));
    assert_eq!(address::parse("# OB "), project("OB", Tab::Board));
    assert_eq!(address::parse("#TEAM"), project("TEAM", Tab::Board));
    assert_eq!(address::parse("#Me"), project("ME", Tab::Board));
    assert_eq!(address::parse("#OB/modules/extra"), project("OB", Tab::Board));
}

// Criterion 2

#[test]
fn should_format_each_tab_and_read_it_back() {
    let expected = ["OB/overview", "OB", "OB/modules", "OB/labels", "OB/archived"];
    for (tab, expected) in EVERY_TAB.into_iter().zip(expected) {
        assert_eq!(address::format("OB", tab), expected);
        for key in ["OB", "ME", "TEAM", "HELP"] {
            assert_eq!(address::parse(&address::format(key, tab)), project(key, tab), "{key} {tab:?}");
        }
    }
}

// Criterion 3

#[test]
fn should_show_four_tabs_and_keep_all_but_archived_on_a_switch() {
    assert_eq!(Tab::SHOWN.map(Tab::title), ["Overview", "Board", "Modules", "Labels"]);
    assert_eq!(Tab::Archived.title(), "Archived Items");
    assert_eq!(Tab::Archived.kept_on_switch(), Tab::Board);
    for tab in Tab::SHOWN {
        assert_eq!(tab.kept_on_switch(), tab);
    }
}

#[test]
fn should_map_slugs_both_ways() {
    assert_eq!(Tab::Board.slug(), None);
    assert_eq!(Tab::from_slug(""), Some(Tab::Board));
    assert_eq!(Tab::from_slug("nope"), None);
    assert_eq!(Tab::from_slug("MoDuLeS"), Some(Tab::Modules));
    for tab in EVERY_TAB {
        if let Some(slug) = tab.slug() {
            assert_eq!(Tab::from_slug(slug), Some(tab));
        }
    }
}

// Criterion 4

#[test]
fn should_move_between_tabs_with_the_keys() {
    let cases = [
        (Some(Tab::Board), "ArrowRight", Some(Tab::Modules)),
        (Some(Tab::Board), "ArrowDown", Some(Tab::Modules)),
        (Some(Tab::Board), "ArrowLeft", Some(Tab::Overview)),
        (Some(Tab::Board), "ArrowUp", Some(Tab::Overview)),
        (Some(Tab::Labels), "ArrowRight", Some(Tab::Overview)),
        (Some(Tab::Overview), "ArrowLeft", Some(Tab::Labels)),
        (Some(Tab::Modules), "Home", Some(Tab::Overview)),
        (Some(Tab::Modules), "End", Some(Tab::Labels)),
        (None, "ArrowRight", Some(Tab::Overview)),
        (None, "ArrowLeft", Some(Tab::Labels)),
        (Some(Tab::Archived), "ArrowRight", Some(Tab::Overview)),
        (Some(Tab::Archived), "ArrowLeft", Some(Tab::Labels)),
        (Some(Tab::Board), "a", None),
        (Some(Tab::Board), "Enter", None),
        (Some(Tab::Board), "Tab", None),
        (None, "Tab", None),
    ];
    for (current, key, expected) in cases {
        assert_eq!(address::tab_key(current, key), expected, "{key} on {current:?}");
    }
}

// Criterion 5

#[test]
fn should_count_open_in_progress_overdue_and_done() {
    let tasks = [
        task(1, json!({ "status": "todo" })),
        task(2, json!({ "status": "doing" })),
        task(3, json!({ "status": "done" })),
        task(4, json!({ "status": "backlog", "due_date": "2026-12-12" })),
        task(5, json!({ "status": "done", "due_date": "2026-12-12" })),
    ];

    assert_eq!(planning::stats(&tasks, "2026-12-13"), Stats { open: 3, in_progress: 1, overdue: 1, done: 2 });
    assert_eq!(planning::stats(&[], "2026-12-13"), Stats::default());
}

// Criterion 6

#[test]
fn should_round_the_percent_halves_up() {
    let cases = [(0, 0, 0), (1, 3, 33), (2, 3, 67), (1, 2, 50), (5, 5, 100), (1, 8, 13), (1, 200, 1), (0, 7, 0)];
    for (done, total, percent) in cases {
        assert_eq!(Progress { done, total }.percent(), percent, "{done}/{total}");
    }
}

#[test]
fn should_count_only_done_tasks_as_done() {
    let tasks = [
        task(1, json!({ "status": "todo" })),
        task(2, json!({ "status": "doing", "completed_at": 5 })),
        task(3, json!({ "status": "done" })),
        task(4, json!({ "status": "backlog" })),
    ];

    assert_eq!(Progress::of(&tasks), Progress { done: 1, total: 4 });
}

// Criterion 7

#[test]
fn should_count_every_status_including_zeros() {
    let tasks = [task(1, json!({ "status": "done" })), task(2, json!({ "status": "done" }))];

    assert_eq!(
        planning::status_counts(&tasks),
        vec![(Status::Done, 2), (Status::Doing, 0), (Status::Todo, 0), (Status::Backlog, 0)]
    );
    assert_eq!(planning::status_counts(&[]).len(), 4);
}

// Criterion 8

#[test]
fn should_add_days_across_months_years_and_leap_days() {
    let cases = [
        ("2026-12-25", 14, "2027-01-08"),
        ("2028-02-20", 10, "2028-03-01"),
        ("2027-02-20", 10, "2027-03-02"),
        ("2026-03-01", -1, "2026-02-28"),
        ("2027-01-01", -1, "2026-12-31"),
        ("2000-02-28", 1, "2000-02-29"),
        ("2100-02-28", 1, "2100-03-01"),
        ("2026-12-13", 0, "2026-12-13"),
        ("2026-01-01", 365, "2027-01-01"),
    ];
    for (date, days, expected) in cases {
        assert_eq!(planning::add_days(date, days).as_deref(), Some(expected), "{date} + {days}");
    }
}

#[test]
fn should_refuse_what_is_not_a_date() {
    let unreadable = [
        "soon",
        "",
        "2026-13-01",
        "2026-00-10",
        "2026-04-31",
        "2027-02-29",
        "2100-02-29",
        "2026-12-00",
        "2026-12",
        "2026-12-13-01",
        "2026/12/13",
        "ééééé-é",
        "２０２６-12-13",
    ];
    for date in unreadable {
        assert_eq!(planning::add_days(date, 1), None, "{date:?}");
    }
}

// Criterion 9

#[test]
fn should_list_overdue_and_coming_open_tasks_soonest_first() {
    let tasks = [
        task(1, json!({ "due_date": "2026-12-27" })),
        task(2, json!({ "due_date": "2026-12-28" })),
        task(3, json!({ "due_date": "2026-12-01", "status": "doing" })),
        task(4, json!({ "due_date": "2026-12-14", "status": "done" })),
        task(5, json!({})),
        task(6, json!({ "due_date": "soon" })),
        task(7, json!({ "due_date": "2026-02-30" })),
        task(9, json!({ "due_date": "2026-12-13", "status": "backlog" })),
        task(8, json!({ "due_date": "2026-12-13" })),
    ];

    assert_eq!(planning::DUE_SOON_DAYS, 14);
    assert_eq!(numbers(&planning::due_soon(&tasks, "2026-12-13")), [3, 8, 9, 1]);
    assert!(planning::due_soon(&tasks, "").is_empty());
}

#[test]
fn should_keep_the_eight_soonest_due_tasks() {
    let tasks: Vec<Task> =
        (1..=10).map(|number| task(number, json!({ "due_date": format!("2026-12-{}", 26 - number) }))).collect();

    assert_eq!(planning::LIST_LIMIT, 8);
    assert_eq!(numbers(&planning::due_soon(&tasks, "2026-12-13")), [10, 9, 8, 7, 6, 5, 4, 3]);
}

// Criterion 10

#[test]
fn should_list_done_tasks_newest_completion_first_with_unknown_times_last() {
    let tasks = [
        task(1, json!({ "status": "done", "completed_at": 100 })),
        task(2, json!({ "status": "done" })),
        task(3, json!({ "status": "done", "completed_at": 300 })),
        task(4, json!({ "status": "doing", "completed_at": 900 })),
        task(5, json!({ "status": "done", "completed_at": 100 })),
        task(6, json!({ "status": "done" })),
    ];

    assert_eq!(numbers(&planning::recently_completed(&tasks)), [3, 5, 1, 6, 2]);
}

#[test]
fn should_keep_the_eight_newest_completions() {
    let tasks: Vec<Task> =
        (1..=10).map(|number| task(number, json!({ "status": "done", "completed_at": number }))).collect();

    assert_eq!(numbers(&planning::recently_completed(&tasks)), [10, 9, 8, 7, 6, 5, 4, 3]);
}

// Criterion 11

#[test]
fn should_count_only_the_tasks_of_a_module_or_label() {
    let tasks = [
        task(1, json!({ "module_id": "m1", "label_ids": ["a"], "status": "done" })),
        task(2, json!({ "module_id": "m1", "label_ids": ["a", "b"] })),
        task(3, json!({ "module_id": "m2", "label_ids": ["b"], "status": "done" })),
        task(4, json!({})),
    ];

    assert_eq!(planning::module_progress(&tasks, "m1"), Progress { done: 1, total: 2 });
    assert_eq!(planning::module_progress(&tasks, "none"), Progress::default());
    assert_eq!(planning::label_progress(&tasks, "b"), Progress { done: 1, total: 2 });
    assert_eq!(planning::label_progress(&tasks, "none"), Progress::default());
}

#[test]
fn should_word_counts() {
    assert_eq!(planning::item_count(0), "0 items");
    assert_eq!(planning::item_count(1), "1 item");
    assert_eq!(planning::item_count(2), "2 items");
    assert_eq!(planning::done_of(Progress { done: 3, total: 5 }), "3 of 5 done");
}

// Criterion 12

#[test]
fn should_order_archived_tasks_newest_first_with_unknown_times_last() {
    let tasks = vec![
        task(1, json!({})),
        task(2, json!({ "archived_at": 100 })),
        task(3, json!({ "archived_at": 300 })),
        task(4, json!({})),
        task(5, json!({ "archived_at": 100 })),
    ];

    assert_eq!(numbers(&planning::newest_archived_first(tasks)), [3, 2, 5, 1, 4]);
}

// Criterion 13

#[test]
fn should_read_a_module_as_the_core_writes_it_and_save_it_whole() {
    let module: Module = serde_json::from_value(json!({
        "id": "m1", "project_id": "p1", "name": "Onboarding", "description": "First run", "sort_order": 4
    }))
    .unwrap();

    assert_eq!((module.project_id.as_str(), module.description.as_str(), module.sort_order), ("p1", "First run", 4));
    assert_eq!(
        module.update_arguments("New", "Desc"),
        json!({ "module": { "id": "m1", "project_id": "p1", "name": "New", "description": "Desc", "sort_order": 4 } })
    );
}

#[test]
fn should_read_a_module_without_a_description() {
    let module: Module = serde_json::from_value(json!({ "id": "m1", "name": "Onboarding" })).unwrap();

    assert_eq!(module.description, "");
}

#[test]
fn should_read_when_a_task_was_archived() {
    assert_eq!(task(1, json!({ "archived_at": 1_800_000_000_000_i64 })).data.archived_at, Some(1_800_000_000_000));
    assert_eq!(task(1, json!({ "archived_at": null })).data.archived_at, None);
    assert_eq!(task(1, json!({})).data.archived_at, None);
}
