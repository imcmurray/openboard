//! Checks of the Sort spec through the public API, with the UI wiring and docs read as text.

use std::collections::HashMap;

use openboard_web::appearance::{Appearance, Scheme, Surface};
use openboard_web::board::{RowKey, Target, apply_move, is_noop, stored_target};
use openboard_web::commands::{Action, Command, Context, OpenItem, ProjectRef, available, matching};
use openboard_web::cues::{DueState, due_state, is_due_soon};
use openboard_web::display::Display;
use openboard_web::model::{Lane, Priority, Status, Task};
use openboard_web::sort::{SORT_KEY, Sort, sorted};
use serde_json::{Value, json};

const BOARD: &str = include_str!("../src/ui/board.rs");
const MENUS: &str = include_str!("../src/ui/board_menus.rs");
const CONTROL: &str = include_str!("../src/ui/sort.rs");

const STATUSES: [Status; 4] = [Status::Backlog, Status::Todo, Status::Doing, Status::Done];

/// A task in lane `l1` at `order`, with `fields` over the defaults.
fn task(id: &str, order: i64, fields: Value) -> Task {
    let mut json = json!({
        "id": id, "project_id": "p1", "lane_id": "l1", "number": order, "title": id, "status": "todo",
        "priority": "none", "sort_order": order, "created_at": order, "kind": "task"
    });
    for (name, value) in fields.as_object().expect("fields are an object") {
        json[name] = value.clone();
    }
    serde_json::from_value(json).expect("a task")
}

fn ids(tasks: &[Task]) -> Vec<&str> {
    tasks.iter().map(|task| task.data.id.as_str()).collect()
}

fn order_of(tasks: &[Task], sort: Sort, status: Status) -> Vec<String> {
    let shown = sorted(tasks.to_vec(), sort, status, &HashMap::new());
    shown.into_iter().map(|task| task.data.id.clone()).collect()
}

/// The tasks of one lane in stored order.
fn stored(tasks: &[Task], lane_id: &str) -> Vec<Task> {
    let mut lane: Vec<Task> = tasks.iter().filter(|task| task.data.lane_id == lane_id).cloned().collect();
    lane.sort_by_key(|task| task.data.sort_order);
    lane
}

/// Manual order a to e; every sort moves something.
fn mixed() -> Vec<Task> {
    vec![
        task("a", 1, json!({ "created_at": 30 })),
        task("b", 2, json!({ "priority": "low", "due_date": "2026-12-25", "created_at": 10 })),
        task("c", 3, json!({ "priority": "urgent", "created_at": 50 })),
        task("d", 4, json!({ "priority": "medium", "due_date": "2026-12-01", "created_at": 20 })),
        task("e", 5, json!({ "priority": "high", "due_date": "2027-01-05", "created_at": 40 })),
    ]
}

// Criterion 1
#[test]
fn should_list_seven_sorts_with_their_titles_and_words() {
    let listed: Vec<(Sort, &str, &str)> = Sort::ALL.into_iter().map(|sort| (sort, sort.title(), sort.word())).collect();

    let wanted = [
        (Sort::Manual, "Manual order", "manual"),
        (Sort::PriorityHigh, "Priority high to low", "priority_high"),
        (Sort::PriorityLow, "Priority low to high", "priority_low"),
        (Sort::DueDate, "Due date", "due"),
        (Sort::Newest, "Newest first", "newest"),
        (Sort::Oldest, "Oldest first", "oldest"),
        (Sort::Updated, "Recently updated", "updated"),
    ];
    assert_eq!(listed, wanted);
    assert_eq!(Sort::default(), Sort::Manual);
}

// Criterion 2
#[test]
fn should_leave_manual_order_unchanged_for_every_status() {
    for status in STATUSES {
        let shown = sorted(mixed(), Sort::Manual, status, &HashMap::new());

        assert_eq!(shown, mixed(), "{status:?}");
    }
}

// Criterion 3
#[test]
fn should_order_by_priority_with_none_last_both_ways() {
    let tasks = mixed();

    assert_eq!(order_of(&tasks, Sort::PriorityHigh, Status::Todo), ["c", "e", "d", "b", "a"]);
    assert_eq!(order_of(&tasks, Sort::PriorityLow, Status::Todo), ["b", "d", "e", "c", "a"]);
}

// Criterion 4
#[test]
fn should_order_by_due_date_with_unreadable_and_missing_dates_last() {
    let tasks = vec![
        task("none", 1, json!({})),
        task("later", 2, json!({ "due_date": "2027-01-05" })),
        task("words", 3, json!({ "due_date": "tomorrow" })),
        task("today", 4, json!({ "due_date": "2026-12-15" })),
        task("empty", 5, json!({ "due_date": "" })),
        task("past", 6, json!({ "due_date": "2026-11-30" })),
        task("short", 7, json!({ "due_date": "2026-1-1" })),
    ];

    let shown = order_of(&tasks, Sort::DueDate, Status::Todo);

    assert_eq!(shown, ["past", "today", "later", "none", "words", "empty", "short"]);
}

// Criterion 5
#[test]
fn should_order_by_creation_time_both_ways() {
    let tasks = mixed();

    assert_eq!(order_of(&tasks, Sort::Newest, Status::Todo), ["c", "e", "a", "d", "b"]);
    assert_eq!(order_of(&tasks, Sort::Oldest, Status::Todo), ["b", "d", "a", "e", "c"]);
}

// Criterion 6
#[test]
fn should_order_by_latest_change_falling_back_to_creation_time() {
    let tasks = vec![
        task("old", 1, json!({ "created_at": 10 })),
        task("unlisted", 2, json!({ "created_at": 500 })),
        task("changed", 3, json!({ "created_at": 20 })),
        task("newer", 4, json!({ "created_at": 30 })),
    ];
    let activity = HashMap::from([("old".to_string(), 100), ("changed".to_string(), 900), ("newer".to_string(), 600)]);

    let shown = sorted(tasks, Sort::Updated, Status::Todo, &activity);

    assert_eq!(ids(&shown), ["changed", "newer", "unlisted", "old"]);
}

// Criterion 7
#[test]
fn should_break_ties_by_due_date_then_manual_order_in_every_sort() {
    // Equal in priority and creation time, so every sort ties on its own key.
    let tied = |id: &str, order: i64, due: Value| {
        task(id, order, json!({ "priority": "high", "created_at": 7, "due_date": due }))
    };
    let tasks = vec![
        tied("none1", 1, Value::Null),
        tied("late", 2, json!("2026-12-30")),
        tied("soon1", 3, json!("2026-12-02")),
        tied("none2", 4, Value::Null),
        tied("soon2", 5, json!("2026-12-02")),
    ];

    for sort in Sort::ALL.into_iter().filter(|sort| *sort != Sort::Manual) {
        let shown = sorted(tasks.clone(), sort, Status::Todo, &HashMap::new());
        assert_eq!(ids(&shown), ["soon1", "soon2", "late", "none1", "none2"], "{sort:?}");

        let again = sorted(shown.clone(), sort, Status::Todo, &HashMap::new());
        assert_eq!(again, shown, "{sort:?}");
    }
}

// Criterion 8
#[test]
fn should_keep_a_done_lane_manual_only_under_priority_and_due_date() {
    let manual = ["a", "b", "c", "d", "e"];
    let tasks = mixed();

    for sort in Sort::ALL.into_iter().filter(|sort| *sort != Sort::Manual) {
        let keeps = matches!(sort, Sort::PriorityHigh | Sort::PriorityLow | Sort::DueDate);
        assert_eq!(order_of(&tasks, sort, Status::Done) == manual, keeps, "{sort:?} Done");
        assert_eq!(sort.keeps_manual(Status::Done), keeps, "{sort:?} Done");
        for status in [Status::Backlog, Status::Todo, Status::Doing] {
            assert_ne!(order_of(&tasks, sort, status), manual, "{sort:?} {status:?}");
            assert!(!sort.keeps_manual(status), "{sort:?} {status:?}");
        }
    }
}

// Criterion 9
#[test]
fn should_read_stored_words_and_leave_display_alone() {
    for sort in Sort::ALL {
        assert_eq!(Sort::from_stored(Some(sort.word())), sort);
    }
    for text in [None, Some(""), Some("sideways"), Some("Due"), Some("\"due\""), Some("Manual order")] {
        assert_eq!(Sort::from_stored(text), Sort::Manual, "{text:?}");
    }
    assert_eq!(SORT_KEY, "openboard.sort");
    let display: Value = serde_json::from_str(&Display::default().to_stored()).expect("JSON");
    assert_eq!(display.as_object().map(|fields| fields.len()), Some(12));
}

fn lanes() -> Vec<Lane> {
    let lane = |id: &str, status, sort_order| Lane { id: id.to_string(), name: id.to_string(), status, sort_order };
    vec![lane("l1", Status::Todo, 1), lane("l2", Status::Doing, 2)]
}

/// Two lanes of three. The stored numbers have gaps and the list is not in stored order.
fn two_lanes() -> Vec<Task> {
    let other = |id: &str, order: i64, fields: Value| {
        let mut all = json!({ "lane_id": "l2", "status": "doing" });
        for (name, value) in fields.as_object().expect("fields are an object") {
            all[name] = value.clone();
        }
        task(id, order, all)
    };
    vec![
        task("c", 9, json!({})),
        task("a", 2, json!({})),
        task("b", 5, json!({ "priority": "urgent", "module_id": "m1", "assignee": "Sam Lee" })),
        other("y", 7, json!({ "priority": "low" })),
        other("x", 3, json!({ "priority": "high" })),
        other("z", 8, json!({})),
    ]
}

// Criterion 10
#[test]
fn should_put_a_card_moved_to_another_lane_last_and_keep_the_others_in_order() {
    let tasks = two_lanes();
    let row = Some(RowKey::Priority(Priority::Urgent));
    let aimed = Target::new("l2".to_string(), Some("x".to_string()), row.clone());

    let target = stored_target(&tasks, "b", &aimed);
    assert_eq!(target, Target::new("l2".to_string(), None, row));

    let moved = apply_move(&tasks, &lanes(), "b", &target).expect("a move");
    assert_eq!(ids(&stored(&moved, "l1")), ["a", "c"]);
    assert_eq!(ids(&stored(&moved, "l2")), ["x", "y", "z", "b"]);
}

// Criterion 11
#[test]
fn should_do_nothing_for_a_drop_in_the_cards_own_lane_and_row() {
    let tasks = two_lanes();
    let rows = [
        None,
        Some(RowKey::Priority(Priority::Urgent)),
        Some(RowKey::Module(Some("m1".to_string()))),
        Some(RowKey::Assignee("Sam Lee".to_string())),
    ];

    for row in rows {
        for before in [None, Some("a"), Some("b"), Some("c"), Some("gone")] {
            let aimed = Target::new("l1".to_string(), before.map(str::to_string), row.clone());

            let target = stored_target(&tasks, "b", &aimed);

            assert_eq!(target.lane_id, "l1");
            assert_eq!(target.row, row);
            assert!(is_noop(&tasks, "b", &target), "{before:?} {row:?}");
        }
    }
}

// Criterion 12
#[test]
fn should_set_only_the_row_value_for_another_row_of_the_same_lane() {
    let tasks = two_lanes();
    let rows = [
        RowKey::Priority(Priority::Low),
        RowKey::Module(Some("m2".to_string())),
        RowKey::Module(None),
        RowKey::Assignee("Ada Park".to_string()),
        RowKey::Assignee(String::new()),
    ];

    for row in rows {
        let aimed = Target::new("l1".to_string(), Some("a".to_string()), Some(row.clone()));

        let target = stored_target(&tasks, "b", &aimed);
        assert!(!is_noop(&tasks, "b", &target), "{row:?}");

        let moved = apply_move(&tasks, &lanes(), "b", &target).expect("a move");
        let lane = stored(&moved, "l1");
        assert_eq!(ids(&lane), ["a", "b", "c"], "{row:?}");
        assert!(row.holds(&lane[1]), "{row:?}");
    }
}

#[test]
fn should_send_an_unknown_card_to_the_end() {
    let aimed = Target::new("l1".to_string(), Some("a".to_string()), None);

    let target = stored_target(&two_lanes(), "gone", &aimed);

    assert_eq!(target, Target::new("l1".to_string(), None, None));
}

// Criterion 13
#[test]
fn should_show_a_moved_card_in_its_sorted_place() {
    let tasks = two_lanes();
    let target = stored_target(&tasks, "b", &Target::new("l2".to_string(), None, None));
    let moved = apply_move(&tasks, &lanes(), "b", &target).expect("a move");

    let shown = sorted(stored(&moved, "l2"), Sort::PriorityHigh, Status::Doing, &HashMap::new());

    assert_eq!(ids(&shown), ["b", "x", "y", "z"]);
}

// Criterion 14
#[test]
fn should_never_change_a_task_by_sorting() {
    let originals = mixed();
    let activity = HashMap::from([("b".to_string(), 99)]);

    for sort in Sort::ALL {
        for status in STATUSES {
            let shown = sorted(originals.clone(), sort, status, &activity);

            assert_eq!(shown.len(), originals.len());
            for task in &originals {
                assert!(shown.contains(task), "{sort:?} {status:?} {}", task.data.id);
            }
        }
    }
}

// Criterion 15
#[test]
fn should_keep_the_sorted_order_in_every_row_cell() {
    let tasks = vec![
        task("a", 1, json!({ "priority": "low", "module_id": "m1", "assignee": "Sam Lee", "created_at": 1 })),
        task("b", 2, json!({ "priority": "high", "created_at": 2 })),
        task("c", 3, json!({ "priority": "low", "module_id": "m1", "assignee": "Sam Lee", "created_at": 3 })),
        task("d", 4, json!({ "priority": "high", "created_at": 4 })),
    ];
    let shown = sorted(tasks, Sort::Newest, Status::Todo, &HashMap::new());
    let cell = |row: RowKey| -> Vec<String> {
        shown.iter().filter(|task| row.holds(task)).map(|task| task.data.id.clone()).collect()
    };

    assert_eq!(cell(RowKey::Module(Some("m1".to_string()))), ["c", "a"]);
    assert_eq!(cell(RowKey::Module(None)), ["d", "b"]);
    assert_eq!(cell(RowKey::Priority(Priority::Low)), ["c", "a"]);
    assert_eq!(cell(RowKey::Priority(Priority::High)), ["d", "b"]);
    assert_eq!(cell(RowKey::Assignee("Sam Lee".to_string())), ["c", "a"]);
    assert_eq!(cell(RowKey::Assignee(String::new())), ["d", "b"]);
}

// Criterion 16
#[test]
fn should_call_today_through_a_week_ahead_due_soon() {
    // The week runs over the end of the year.
    let today = "2026-12-28";
    for due in ["2026-12-28", "2026-12-31", "2027-01-01", "2027-01-04"] {
        assert!(is_due_soon(Some(due), Status::Todo, today), "{due}");
        assert_ne!(due_state(Some(due), Status::Todo, today), DueState::Overdue, "{due}");
    }
    for due in [Some("2026-12-27"), Some("2027-01-05"), Some("soon"), Some(""), None] {
        assert!(!is_due_soon(due, Status::Todo, today), "{due:?}");
    }
    for status in [Status::Backlog, Status::Doing] {
        assert!(is_due_soon(Some("2026-12-30"), status, today), "{status:?}");
    }
    assert!(!is_due_soon(Some("2026-12-30"), Status::Done, today));
}

fn context(sort: Option<Sort>) -> Context {
    let project = ProjectRef { id: "p1".to_string(), name: "Openboard".to_string(), key: "OB".to_string() };
    Context {
        admin: false,
        project_page: Some(project.clone()),
        current_project_id: Some("p1".to_string()),
        projects: vec![project],
        team: Vec::new(),
        appearance: Appearance { surface: Surface::Glass, scheme: Scheme::System },
        item: None,
        sidebar_hidden: false,
        sort,
    }
}

fn open_item() -> OpenItem {
    OpenItem {
        task_id: "t12".to_string(),
        project_id: "p1".to_string(),
        shown_id: "OB-12".to_string(),
        lane_id: "l1".to_string(),
        status: Status::Todo,
        priority: Priority::Medium,
        assignee: String::new(),
        pinned: false,
        lanes: lanes(),
    }
}

fn sort_commands(context: &Context) -> Vec<Command> {
    available(context).into_iter().filter(|command| command.title.starts_with("Sort:")).collect()
}

// Criterion 17
#[test]
fn should_offer_every_sort_but_the_active_one() {
    for active in Sort::ALL {
        let got: Vec<(String, Action, Option<&str>)> = sort_commands(&context(Some(active)))
            .into_iter()
            .map(|command| (command.title, command.action, command.shortcut))
            .collect();

        let wanted: Vec<(String, Action, Option<&str>)> = Sort::ALL
            .into_iter()
            .filter(|sort| *sort != active)
            .map(|sort| (format!("Sort: {}", sort.title()), Action::Sort(sort), None))
            .collect();
        assert_eq!(got, wanted, "{active:?}");
    }
}

#[test]
fn should_offer_no_sort_without_the_control_or_a_project_page() {
    assert_eq!(sort_commands(&context(None)), Vec::new());
    let away = Context { project_page: None, ..context(Some(Sort::Manual)) };
    assert_eq!(sort_commands(&away), Vec::new());
}

#[test]
fn should_place_sort_commands_after_the_item_and_before_the_appearance() {
    let open = Context { item: Some(open_item()), ..context(Some(Sort::Manual)) };
    let titles: Vec<String> = available(&open).into_iter().map(|command| command.title).collect();
    let at = |wanted: &str| titles.iter().position(|title| title == wanted).expect(wanted);

    let first = at("Sort: Priority high to low");

    assert!(at("Copy OB-12") < first);
    assert_eq!(at("Sort: Recently updated"), first + 5);
    assert_eq!(at("Use Solid"), first + 6);
}

// Criterion 18
#[test]
fn should_list_setting_the_priority_before_any_sort() {
    let open = Context { item: Some(open_item()), ..context(Some(Sort::Manual)) };

    let found = matching(available(&open), "priority high");

    assert_eq!(found.first().map(|command| command.title.as_str()), Some("Set OB-12 Priority to High"));
}

#[test]
fn should_find_the_sorts_by_their_keywords() {
    let found = matching(available(&context(Some(Sort::Manual))), "arrange cards");

    assert_eq!(found.len(), 6);
}

/// The source from `start` up to the next line that closes a top-level item.
fn item<'a>(source: &'a str, start: &str) -> &'a str {
    let from = source.find(start).unwrap_or_else(|| panic!("no {start}"));
    let rest = &source[from..];
    &rest[..rest.find("\n}").expect("the item closes")]
}

// Criterion 19
#[test]
fn should_sort_the_board_and_list_in_one_place() {
    assert!(item(BOARD, "fn visible_columns(").contains("sorted(tasks, sort, lane.status, &activity)"));
    assert!(item(BOARD, "pub fn Board(").contains("visible_columns(state)"));
    assert!(item(BOARD, "pub fn List(").contains("visible_columns(state)"));
}

// Criterion 20
#[test]
fn should_aim_through_stored_target_and_change_nothing_without_a_target() {
    let aim = item(BOARD, "fn aim(");
    let stored_at = aim.find("stored_target(").expect("aim uses stored_target");
    assert!(stored_at < aim.find("is_noop(").expect("aim checks for no change"));

    let drop = item(BOARD, "fn finish_drop(");
    let without = drop.find("let Some(target) = target else").expect("the branch without a target");
    let branch = &drop[without..without + drop[without..].find("return;").expect("it returns")];
    assert!(branch.contains("if is_sorted(state)"));
    assert!(branch.contains("show_hint(state)"));
    assert!(!branch.contains("state.change"));
    assert_eq!(drop.matches("show_hint(").count(), 1);
    assert!(without < drop.find("state.change(").expect("a move is sent"));
}

#[test]
fn should_set_the_change_time_before_the_moved_tasks() {
    let drop = item(BOARD, "fn finish_drop(");

    let activity = drop.find("state.activity.update").expect("the change time is set");

    assert!(activity < drop.find("state.tasks.set(").expect("the tasks are set"));
}

// Criterion 21
#[test]
fn should_wire_the_sort_button_its_menu_and_the_way_back() {
    for wanted in ["aria-haspopup=\"menu\"", "aria-expanded=", "data-sort-options", "MenuKind::Sort"] {
        assert!(CONTROL.contains(wanted), "{wanted}");
    }
    assert!(MENUS.contains("MenuKind::Sort => \"[data-sort-options]\""));
    let named = CONTROL.find("aria-label=\"Back to manual order\"").expect("the × is named");
    let before = &CONTROL[..named];
    let opened = &before[before.rfind('<').expect("inside an element")..];
    assert!(opened.starts_with("<button"), "{opened}");
    assert!(opened.contains("type=\"button\""));
}

// Criterion 25: the palette's Sort commands don't split the open item's section.
#[test]
fn should_document_the_sort_commands_after_the_open_item_section() {
    let palette = include_str!("../../docs/web/07-search-commands-shortcuts.md");
    let at = |wanted: &str| palette.find(wanted).unwrap_or_else(|| panic!("no {wanted}"));

    let sort = at("#### Sort");

    assert!(at("img/palette-item-commands.webp") < sort);
    assert!(sort < at("#### Look and help"));
}

// Criterion 25
#[test]
fn should_document_sort() {
    let board = include_str!("../../docs/web/04-board-and-list.md");
    let from = board.find("\n## Sort\n").expect("a Sort section");
    let section = &board[from + 1..];
    let section = &section[..section[3..].find("\n## ").map_or(section.len(), |end| end + 3)];
    for sort in Sort::ALL {
        assert!(section.contains(sort.title()), "{}", sort.title());
    }
    assert!(section.contains("tie"), "ties");
    for wanted in ["no priority", "Done lanes", "Dragging", "Back to manual order", "this browser", "yours alone"] {
        assert!(section.contains(wanted), "{wanted}");
    }

    let others = [
        ("01", include_str!("../../docs/web/01-getting-started.md")),
        ("07", include_str!("../../docs/web/07-search-commands-shortcuts.md")),
        ("08", include_str!("../../docs/web/08-look-and-themes.md")),
        ("09", include_str!("../../docs/web/09-roles-and-permissions.md")),
        ("11", include_str!("../../docs/web/11-faq-troubleshooting.md")),
        ("docs index", include_str!("../../docs/web/README.md")),
        ("README", include_str!("../../README.md")),
        ("AGENTS", include_str!("../../AGENTS.md")),
    ];
    for (name, text) in others {
        assert!(text.contains("Sort"), "{name}");
    }
}
