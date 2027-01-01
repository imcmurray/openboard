//! Checks of the Home page and keyboard shortcuts spec (criteria 1 to 16) through the public API.

use openboard_web::address::{self, Address, Tab};
use openboard_web::appearance::{Appearance, Scheme, Surface};
use openboard_web::commands::{
    Action, Command, Context, OpenItem, ProjectRef, Step, available, done_lane, matches, matching, next_lane,
};
use openboard_web::home::{self, IN_PROGRESS_LIMIT, OVERDUE_LIMIT, WEEK_DAYS, WEEK_LIMIT};
use openboard_web::model::{Lane, Priority, Status, Task};
use openboard_web::shortcuts::{self, GROUPS, LIST, Press, SEQUENCE_MS, SIDEBAR_KEY, Sequence, Shortcut, Situation};
use serde_json::{Value, json};

// ---------------------------------------------------------------- Home

const TODAY: &str = "2026-12-13";

/// A to-do task with no date, with some fields replaced.
fn task(id: &str, fields: Value) -> Task {
    let mut json = json!({
        "id": id, "project_id": "p1", "lane_id": "l1", "number": 1, "title": id, "notes": "",
        "status": "todo", "priority": "none", "due_date": null, "sort_order": 1, "created_at": 1,
        "completed_at": null, "commit_id": "", "commit_date": null, "label_ids": [], "kind": "task",
        "cycle_id": null, "module_id": null, "archived_at": null, "agent": "", "agent_session": "",
        "assignee": ""
    });
    for (name, value) in fields.as_object().expect("an object") {
        json[name] = value.clone();
    }
    serde_json::from_value(json).expect("a task")
}

fn due(id: &str, date: &str) -> Task {
    task(id, json!({ "due_date": date }))
}

fn ids(tasks: &[Task]) -> Vec<&str> {
    tasks.iter().map(|task| task.data.id.as_str()).collect()
}

#[test]
fn should_greet_by_the_hour_at_every_boundary() {
    let wanted = [
        (0, "Good evening"),
        (4, "Good evening"),
        (5, "Good morning"),
        (11, "Good morning"),
        (12, "Good afternoon"),
        (17, "Good afternoon"),
        (18, "Good evening"),
        (23, "Good evening"),
        (24, "Good evening"),
        (99, "Good evening"),
    ];
    for (hour, greeting) in wanted {
        assert_eq!(home::greeting(hour), greeting, "hour {hour}");
    }
}

#[test]
fn should_write_the_full_date() {
    let wanted = [
        ("2026-12-13", "Sunday, December 13, 2026"),
        ("2024-02-29", "Thursday, February 29, 2024"),
        ("1970-01-01", "Thursday, January 1, 1970"),
        ("2000-02-29", "Tuesday, February 29, 2000"),
        ("2027-01-04", "Monday, January 4, 2027"),
        ("2026-03-06", "Friday, March 6, 2026"),
        ("2026-04-01", "Wednesday, April 1, 2026"),
        ("2026-05-02", "Saturday, May 2, 2026"),
    ];
    for (date, text) in wanted {
        assert_eq!(home::full_date(date).as_deref(), Some(text), "{date}");
    }
}

#[test]
fn should_write_no_date_for_an_invalid_one() {
    for date in ["2026-02-30", "2025-02-29", "2026-13-01", "2026-00-10", "2026-12-00", "x", ""] {
        assert_eq!(home::full_date(date), None, "{date:?}");
    }
}

#[test]
fn should_keep_only_open_past_due_items_in_overdue() {
    let tasks = [
        due("old", "2026-11-17"),
        due("today", TODAY),
        due("later", "2026-12-14"),
        task("done", json!({ "due_date": "2026-11-01", "status": "done" })),
        task("archived", json!({ "due_date": "2026-11-01", "archived_at": 5 })),
        task("undated", json!({})),
        due("blank", ""),
        due("words", "soon"),
        due("impossible", "2026-11-31"),
        task("doing", json!({ "due_date": "2026-12-12", "status": "doing" })),
        task("backlog", json!({ "due_date": "2026-12-11", "status": "backlog" })),
    ];

    assert_eq!(ids(&home::overdue(&tasks, TODAY)), ["old", "backlog", "doing"]);
}

#[test]
fn should_sort_overdue_oldest_first_with_ties_in_input_order_and_cap_it() {
    let tasks =
        [due("c", "2026-12-01"), due("z-first", "2026-10-05"), due("a-second", "2026-10-05"), due("b", "2025-12-31")];
    assert_eq!(ids(&home::overdue(&tasks, TODAY)), ["b", "z-first", "a-second", "c"]);

    // Ten items, newest first: the cap keeps the eight oldest.
    let many: Vec<Task> = (1..=10).rev().map(|day| due(&format!("d{day}"), &format!("2026-11-{day:02}"))).collect();
    let got = home::overdue(&many, TODAY);

    assert_eq!(OVERDUE_LIMIT, 8);
    assert_eq!(ids(&got), ["d1", "d2", "d3", "d4", "d5", "d6", "d7", "d8"]);
}

#[test]
fn should_keep_today_through_a_week_ahead_in_due_this_week() {
    let tasks = [
        due("last-day", "2026-12-20"),
        due("after", "2026-12-21"),
        due("yesterday", "2026-12-12"),
        due("today", TODAY),
        task("done", json!({ "due_date": "2026-12-15", "status": "done" })),
        task("archived", json!({ "due_date": "2026-12-15", "archived_at": 5 })),
        task("undated", json!({})),
        due("words", "soon"),
        due("middle", "2026-12-16"),
    ];

    assert_eq!(WEEK_DAYS, 7);
    assert_eq!(ids(&home::due_this_week(&tasks, TODAY)), ["today", "middle", "last-day"]);
}

#[test]
fn should_carry_due_this_week_over_the_new_year() {
    let tasks = [due("in", "2027-01-04"), due("out", "2027-01-05"), due("eve", "2026-12-31")];

    assert_eq!(ids(&home::due_this_week(&tasks, "2026-12-28")), ["eve", "in"]);
}

#[test]
fn should_sort_and_cap_due_this_week_and_need_a_valid_today() {
    let mut many: Vec<Task> = (14..=20).rev().map(|day| due(&format!("d{day}"), &format!("2026-12-{day}"))).collect();
    many.push(due("tie-a", TODAY));
    many.push(due("tie-b", TODAY));
    many.push(due("tie-c", "2026-12-14"));

    let got = home::due_this_week(&many, TODAY);

    assert_eq!(WEEK_LIMIT, 8);
    assert_eq!(ids(&got), ["tie-a", "tie-b", "d14", "tie-c", "d15", "d16", "d17", "d18"]);
    assert!(home::due_this_week(&many, "bad").is_empty());
}

#[test]
fn should_keep_doing_items_in_input_order_and_cap_them() {
    let doing = |id: &str| task(id, json!({ "status": "doing" }));
    let mut tasks = vec![
        doing("z"),
        task("todo", json!({})),
        task("done", json!({ "status": "done" })),
        task("archived", json!({ "status": "doing", "archived_at": 5 })),
        task("backlog", json!({ "status": "backlog" })),
        task("a", json!({ "status": "doing", "due_date": "2026-01-01" })),
    ];
    assert_eq!(ids(&home::in_progress(&tasks)), ["z", "a"]);

    tasks.extend((0..12).map(|n| doing(&format!("n{n}"))));
    let got = home::in_progress(&tasks);

    assert_eq!(IN_PROGRESS_LIMIT, 10);
    assert_eq!(ids(&got), ["z", "a", "n0", "n1", "n2", "n3", "n4", "n5", "n6", "n7"]);
}

#[test]
fn should_count_only_the_projects_unarchived_items() {
    let tasks = [
        task("done", json!({ "status": "done" })),
        task("todo", json!({})),
        task("doing", json!({ "status": "doing" })),
        task("backlog", json!({ "status": "backlog" })),
        task("archived", json!({ "status": "done", "archived_at": 5 })),
        task("other", json!({ "status": "done", "project_id": "p2" })),
    ];

    let progress = home::project_progress(&tasks, "p1");

    assert_eq!((progress.done, progress.total, progress.percent()), (1, 4, 25));
    let none = home::project_progress(&tasks, "nothing");
    assert_eq!((none.done, none.total, none.percent()), (0, 0, 0));
}

// ---------------------------------------------------------------- Shortcuts

/// A project page with an item open and nothing in the way.
fn free() -> Situation {
    Situation {
        signed_in: true,
        has_projects: true,
        project_page: true,
        has_project: true,
        item_open: true,
        ..Situation::default()
    }
}

fn press(key: &str) -> Press {
    Press { key: key.to_string(), ..Press::default() }
}

/// One press with nothing waiting.
fn once(key: Press, situation: Situation) -> Option<Shortcut> {
    shortcuts::decide(&key, &situation, &mut Sequence::default(), 0.0)
}

/// Each press with its time, on one sequence; the answers in order.
fn run(presses: &[(&str, f64)], situation: Situation) -> Vec<Option<Shortcut>> {
    let mut sequence = Sequence::default();
    presses.iter().map(|(key, at)| shortcuts::decide(&press(key), &situation, &mut sequence, *at)).collect()
}

fn singles() -> Vec<(&'static str, Shortcut)> {
    vec![
        ("n", Shortcut::NewWorkItem),
        ("N", Shortcut::NewWorkItem),
        ("/", Shortcut::Search),
        ("p", Shortcut::AllProjects),
        ("P", Shortcut::AllProjects),
        ("\\", Shortcut::ToggleSidebar),
        ("?", Shortcut::ShowShortcuts),
        ("1", Shortcut::OpenTab(Tab::Overview)),
        ("2", Shortcut::OpenTab(Tab::Board)),
        ("3", Shortcut::OpenTab(Tab::Modules)),
        ("4", Shortcut::OpenTab(Tab::Labels)),
        ("]", Shortcut::NextLane),
        ("[", Shortcut::PreviousLane),
        ("r", Shortcut::Rename),
        ("R", Shortcut::Rename),
    ]
}

/// Every key the plain rule covers, "g" included.
fn every_key() -> Vec<&'static str> {
    let mut keys: Vec<&str> = singles().into_iter().map(|(key, _)| key).collect();
    keys.extend(["g", "G"]);
    keys
}

#[test]
fn should_map_each_single_key() {
    for (key, shortcut) in singles() {
        assert_eq!(once(press(key), free()), Some(shortcut), "{key}");
    }
}

#[test]
fn should_allow_shift() {
    for (key, shortcut) in [("?", Shortcut::ShowShortcuts), ("N", Shortcut::NewWorkItem)] {
        let shifted = Press { shift: true, ..press(key) };

        assert_eq!(once(shifted, free()), Some(shortcut), "{key}");
    }
}

#[test]
fn should_do_nothing_for_other_keys() {
    for key in ["x", "5", "0", "h", "m", "t", "a", "Tab", "ArrowLeft", "Escape", "Enter", "F5", " ", ""] {
        let mut sequence = Sequence::default();

        assert_eq!(shortcuts::decide(&press(key), &free(), &mut sequence, 0.0), None, "{key:?}");
        assert_eq!(sequence.started, None, "{key:?}");
    }
}

#[test]
fn should_not_fire_while_typing_busy_handled_or_signed_out() {
    let blocked = [
        Situation { typing: true, ..free() },
        Situation { typing: true, in_panel: true, ..free() },
        Situation { busy: true, ..free() },
        Situation { handled: true, ..free() },
        Situation { signed_in: false, ..free() },
    ];
    for situation in blocked {
        for key in every_key() {
            let mut sequence = Sequence::default();

            assert_eq!(shortcuts::decide(&press(key), &situation, &mut sequence, 0.0), None, "{key} {situation:?}");
            assert_eq!(sequence.started, None, "{key} {situation:?}");
        }
    }
}

#[test]
fn should_not_fire_with_control_meta_or_alt() {
    for key in every_key() {
        let held =
            [Press { ctrl: true, ..press(key) }, Press { meta: true, ..press(key) }, Press { alt: true, ..press(key) }];
        for held in held {
            let mut sequence = Sequence::default();

            assert_eq!(shortcuts::decide(&held, &free(), &mut sequence, 0.0), None, "{held:?}");
            assert_eq!(sequence.started, None, "{held:?}");
        }
    }
}

#[test]
fn should_need_a_project_page_for_the_tab_keys() {
    let away = Situation { project_page: false, ..free() };
    for key in ["1", "2", "3", "4"] {
        assert_eq!(once(press(key), away), None, "{key}");
    }
    assert_eq!(once(press("n"), away), Some(Shortcut::NewWorkItem));
}

#[test]
fn should_need_an_open_item_for_the_item_keys() {
    let closed = Situation { item_open: false, ..free() };
    for key in ["]", "[", "r", "R"] {
        assert_eq!(once(press(key), closed), None, "{key}");
    }
}

#[test]
fn should_need_projects_for_new_and_all_projects() {
    let empty = Situation { has_projects: false, has_project: false, ..free() };
    for key in ["n", "p"] {
        assert_eq!(once(press(key), empty), None, "{key}");
    }
    assert_eq!(once(press("/"), empty), Some(Shortcut::Search));
    assert_eq!(once(press("?"), empty), Some(Shortcut::ShowShortcuts));
    assert_eq!(once(press("\\"), empty), Some(Shortcut::ToggleSidebar));
}

#[test]
fn should_go_places_with_g_then_a_letter() {
    let wanted = [
        ("h", Shortcut::GoHome),
        ("H", Shortcut::GoHome),
        ("m", Shortcut::GoMyWork),
        ("t", Shortcut::GoTeam),
        ("a", Shortcut::GoArchived),
    ];
    for (second, shortcut) in wanted {
        assert_eq!(run(&[("g", 0.0), (second, 1000.0)], free()), [None, Some(shortcut)], "g {second}");
    }
    assert_eq!(run(&[("G", 0.0), ("h", 1.0)], free()), [None, Some(Shortcut::GoHome)]);
}

#[test]
fn should_go_home_from_a_page_with_nothing_open() {
    let bare = Situation { signed_in: true, ..Situation::default() };

    assert_eq!(run(&[("g", 0.0), ("h", 1.0)], bare), [None, Some(Shortcut::GoHome)]);
    assert_eq!(run(&[("g", 0.0), ("a", 1.0), ("h", 2.0)], bare), [None, None, None]);
}

#[test]
fn should_wait_for_the_second_key_up_to_the_limit() {
    assert_eq!(SEQUENCE_MS, 1500.0);
    assert_eq!(run(&[("g", 0.0), ("h", 1500.0)], free()), [None, Some(Shortcut::GoHome)]);
    assert_eq!(run(&[("g", 0.0), ("h", 1600.0)], free()), [None, None]);
    assert_eq!(run(&[("g", 0.0), ("n", 1600.0)], free()), [None, Some(Shortcut::NewWorkItem)]);
    // A late "g" starts again.
    assert_eq!(run(&[("g", 0.0), ("g", 1600.0), ("h", 2000.0)], free()), [None, None, Some(Shortcut::GoHome)]);
}

#[test]
fn should_cancel_the_sequence_on_any_other_key() {
    for other in ["x", "g", "n", "1", "/", "?", "]", "r", "Escape", "Enter"] {
        let got = run(&[("g", 0.0), (other, 100.0), ("h", 200.0)], free());

        assert_eq!(got, [None, None, None], "g {other} h");
    }
    // Used up: the next key is a single key again.
    let got = run(&[("g", 0.0), ("x", 1.0), ("n", 2.0)], free());
    assert_eq!(got, [None, None, Some(Shortcut::NewWorkItem)]);
    let got = run(&[("g", 0.0), ("h", 1.0), ("h", 2.0)], free());
    assert_eq!(got, [None, Some(Shortcut::GoHome), None]);
}

#[test]
fn should_keep_waiting_through_modifier_keys() {
    for modifier in ["Shift", "Control", "Alt", "Meta", "CapsLock", "OS"] {
        let got = run(&[("g", 0.0), (modifier, 100.0), ("h", 200.0)], free());

        assert_eq!(got, [None, None, Some(Shortcut::GoHome)], "{modifier}");
    }
}

#[test]
fn should_drop_a_waiting_g_when_the_next_press_may_not_fire() {
    let blocked = [
        (press("h"), Situation { typing: true, ..free() }),
        (press("h"), Situation { busy: true, ..free() }),
        (press("h"), Situation { handled: true, ..free() }),
        (Press { ctrl: true, ..press("h") }, free()),
    ];
    for (second, situation) in blocked {
        let mut sequence = Sequence::default();
        shortcuts::decide(&press("g"), &free(), &mut sequence, 0.0);
        assert_eq!(sequence.started, Some(0.0));

        assert_eq!(shortcuts::decide(&second, &situation, &mut sequence, 1.0), None, "{second:?}");

        assert_eq!(sequence.started, None, "{second:?} {situation:?}");
        assert_eq!(shortcuts::decide(&press("h"), &free(), &mut sequence, 2.0), None);
    }
}

fn enter(ctrl: bool, meta: bool) -> Press {
    Press { ctrl, meta, ..press("Enter") }
}

#[test]
fn should_mark_done_from_the_body_and_the_panel() {
    for key in [enter(true, false), enter(false, true)] {
        let panel = Situation { in_panel: true, ..free() };
        for situation in [free(), panel, Situation { typing: true, ..panel }] {
            assert_eq!(once(key.clone(), situation), Some(Shortcut::MarkDone), "{key:?} {situation:?}");
        }
    }
}

#[test]
fn should_not_mark_done_where_it_may_not_fire() {
    let blocked = [
        Situation { typing: true, ..free() },
        Situation { busy: true, ..free() },
        Situation { busy: true, typing: true, in_panel: true, ..free() },
        Situation { handled: true, ..free() },
        Situation { signed_in: false, ..free() },
        Situation { item_open: false, ..free() },
    ];
    for situation in blocked {
        assert_eq!(once(enter(true, false), situation), None, "{situation:?}");
        assert_eq!(once(enter(false, true), situation), None, "{situation:?}");
    }
    let keys = [
        press("Enter"),
        Press { alt: true, ..enter(true, false) },
        Press { shift: true, ..enter(true, false) },
        Press { alt: true, ..enter(false, true) },
        Press { shift: true, ..enter(false, true) },
    ];
    for key in keys {
        assert_eq!(once(key.clone(), free()), None, "{key:?}");
    }
}

#[test]
fn should_clear_a_waiting_g_on_mark_done() {
    let mut sequence = Sequence::default();
    shortcuts::decide(&press("g"), &free(), &mut sequence, 0.0);

    let got = shortcuts::decide(&enter(true, false), &free(), &mut sequence, 1.0);

    assert_eq!(got, Some(Shortcut::MarkDone));
    assert_eq!(sequence.started, None);
}

#[test]
fn should_list_the_dialog_rows_of_the_spec() {
    let wanted: &[(&str, &[&str], &str)] = &[
        ("General", &["N"], "New Work Item"),
        ("General", &["/", "Ctrl", "K"], "Search"),
        ("General", &["P"], "All projects"),
        ("General", &["Alt", "Shift", "←"], "Previous project"),
        ("General", &["Alt", "Shift", "→"], "Next project"),
        ("General", &["\\"], "Hide or show the sidebar"),
        ("General", &["?"], "Keyboard shortcuts"),
        ("Go to", &["G", "H"], "Home"),
        ("Go to", &["G", "M"], "My work"),
        ("Go to", &["G", "T"], "Team"),
        ("Go to", &["G", "A"], "Archived Items"),
        ("Go to", &["1"], "Overview"),
        ("Go to", &["2"], "Board"),
        ("Go to", &["3"], "Modules"),
        ("Go to", &["4"], "Labels"),
        ("Work item", &["]"], "Move to next lane"),
        ("Work item", &["["], "Move to previous lane"),
        ("Work item", &["Ctrl", "Enter"], "Mark as Done"),
        ("Work item", &["R"], "Rename"),
        ("Work item", &["Esc"], "Close the panel"),
    ];
    // The two "Search" rows may be written as one.
    let mut got: Vec<(&str, Vec<&str>, &str)> = Vec::new();
    for row in LIST {
        match got.last_mut() {
            Some(last) if last.2 == row.what && last.0 == row.group => last.1.extend(row.keys),
            _ => got.push((row.group, row.keys.to_vec(), row.what)),
        }
    }
    let wanted: Vec<(&str, Vec<&str>, &str)> =
        wanted.iter().map(|(group, keys, what)| (*group, keys.to_vec(), *what)).collect();

    assert_eq!(got, wanted);
    assert_eq!(GROUPS, ["General", "Go to", "Work item"]);
    assert!(LIST.iter().map(|row| row.keys.len()).sum::<usize>() >= 10);
}

#[test]
fn should_press_what_the_dialog_lists() {
    let pressed = |what: &str| {
        let row = LIST.iter().find(|row| row.what == what).unwrap_or_else(|| panic!("no row {what}"));
        let mut sequence = Sequence::default();
        let mut got = None;
        if row.keys == ["Ctrl", "Enter"] {
            return once(enter(true, false), free());
        }
        for key in row.keys {
            got = shortcuts::decide(&press(&key.to_lowercase()), &free(), &mut sequence, 0.0);
        }
        got
    };
    let wanted = [
        ("New Work Item", Shortcut::NewWorkItem),
        ("All projects", Shortcut::AllProjects),
        ("Hide or show the sidebar", Shortcut::ToggleSidebar),
        ("Keyboard shortcuts", Shortcut::ShowShortcuts),
        ("Home", Shortcut::GoHome),
        ("My work", Shortcut::GoMyWork),
        ("Team", Shortcut::GoTeam),
        ("Archived Items", Shortcut::GoArchived),
        ("Overview", Shortcut::OpenTab(Tab::Overview)),
        ("Board", Shortcut::OpenTab(Tab::Board)),
        ("Modules", Shortcut::OpenTab(Tab::Modules)),
        ("Labels", Shortcut::OpenTab(Tab::Labels)),
        ("Move to next lane", Shortcut::NextLane),
        ("Move to previous lane", Shortcut::PreviousLane),
        ("Mark as Done", Shortcut::MarkDone),
        ("Rename", Shortcut::Rename),
    ];
    for (what, shortcut) in wanted {
        assert_eq!(pressed(what), Some(shortcut), "{what}");
    }
}

#[test]
fn should_read_and_write_the_sidebar_choice() {
    assert_eq!(SIDEBAR_KEY, "openboard.sidebar.hidden");
    assert!(shortcuts::sidebar_hidden_from_stored(Some("true")));
    for stored in [None, Some("false"), Some("x"), Some("TRUE"), Some("")] {
        assert!(!shortcuts::sidebar_hidden_from_stored(stored), "{stored:?}");
    }
    for hidden in [true, false] {
        let stored = shortcuts::sidebar_to_stored(hidden);

        assert_eq!(stored, if hidden { "true" } else { "false" });
        assert_eq!(shortcuts::sidebar_hidden_from_stored(Some(stored)), hidden);
    }
}

// ---------------------------------------------------------------- Address and commands

#[test]
fn should_keep_home_as_a_project_key_in_the_address() {
    for hash in ["", "#"] {
        assert_eq!(address::parse(hash), Address::Home, "{hash:?}");
    }
    for hash in ["#home", "#HOME", "#Home"] {
        let parsed = address::parse(hash);

        assert!(matches!(&parsed, Address::Project { key, .. } if key == "HOME"), "{hash}: {parsed:?}");
    }
}

fn lane(id: &str, name: &str, status: Status) -> Lane {
    Lane { id: id.to_string(), name: name.to_string(), status, sort_order: 0 }
}

fn lanes() -> Vec<Lane> {
    vec![
        lane("l0", "Backlog", Status::Backlog),
        lane("l1", "To Do", Status::Todo),
        lane("l2", "In Progress", Status::Doing),
        lane("l3", "Done", Status::Done),
    ]
}

fn item(lane_id: &str, status: Status) -> OpenItem {
    OpenItem {
        task_id: "t12".to_string(),
        project_id: "p1".to_string(),
        shown_id: "OB-12".to_string(),
        lane_id: lane_id.to_string(),
        status,
        priority: Priority::Medium,
        assignee: String::new(),
        pinned: false,
        lanes: lanes(),
    }
}

fn context(admin: bool, sidebar_hidden: bool) -> Context {
    let ob = ProjectRef { id: "p1".to_string(), name: "Openboard".to_string(), key: "OB".to_string() };
    Context {
        admin,
        project_page: Some(ob.clone()),
        current_project_id: Some("p1".to_string()),
        projects: vec![ob],
        team: vec!["Ian".to_string()],
        appearance: Appearance { surface: Surface::Glass, scheme: Scheme::System },
        item: Some(item("l1", Status::Todo)),
        sidebar_hidden,
        sort: None,
    }
}

fn find(commands: &[Command], title: &str) -> Command {
    commands.iter().find(|c| c.title == title).cloned().unwrap_or_else(|| panic!("no command {title}"))
}

#[test]
fn should_give_the_commands_their_keys() {
    let wanted = [
        ("New Work Item…", "N"),
        ("Go to Home", "G H"),
        ("Go to My work", "G M"),
        ("Go to Team", "G T"),
        ("All Projects…", "P"),
        ("Go to Overview", "1"),
        ("Go to Board", "2"),
        ("Go to Modules", "3"),
        ("Go to Labels", "4"),
        ("Archived Items in Openboard", "G A"),
        ("Mark OB-12 as Done", "Ctrl+Enter"),
        ("Move OB-12 to Next Lane", "]"),
        ("Move OB-12 to Previous Lane", "["),
        ("Rename OB-12", "R"),
        ("Hide Sidebar", "\\"),
        ("Keyboard Shortcuts", "?"),
    ];
    for admin in [true, false] {
        let all = available(&context(admin, false));
        for (title, keys) in wanted {
            assert_eq!(find(&all, title).shortcut, Some(keys), "{title} (admin {admin})");
        }
    }
}

#[test]
fn should_offer_show_sidebar_when_it_is_hidden() {
    let all = available(&context(false, true));

    let show = find(&all, "Show Sidebar");

    assert_eq!((show.action, show.shortcut), (Action::ToggleSidebar, Some("\\")));
    assert!(!all.iter().any(|c| c.title == "Hide Sidebar"));
}

#[test]
fn should_find_go_home_first_for_admins_and_members() {
    for admin in [true, false] {
        let found = matching(available(&context(admin, false)), "go home");

        let first = found.first().expect("a match");
        assert_eq!((first.title.as_str(), &first.action, first.shortcut), ("Go to Home", &Action::Home, Some("G H")));
    }
}

#[test]
fn should_find_the_new_commands_by_their_keywords() {
    let all = available(&context(true, false));
    let wanted: [(&str, &[&str]); 6] = [
        ("Go to Home", &["start", "dashboard", "greeting"]),
        ("Move OB-12 to Next Lane", &["status", "lane", "forward"]),
        ("Move OB-12 to Previous Lane", &["status", "lane", "back"]),
        ("Rename OB-12", &["title", "edit"]),
        ("Hide Sidebar", &["toggle", "navigation", "panel"]),
        ("Keyboard Shortcuts", &["keys", "help", "hotkeys"]),
    ];
    for (title, words) in wanted {
        let command = find(&all, title);
        for word in words {
            assert!(matches(&command, word), "{word} should match {title}");
        }
    }
    let go_home = find(&all, "Go to Home");
    for word in ["overview", "work", "new"] {
        assert!(!matches(&go_home, word), "{word} should not match Go to Home");
    }
}

#[test]
fn should_step_to_the_neighbouring_lane() {
    let middle = item("l1", Status::Todo);

    assert_eq!(next_lane(&middle, Step::Next).as_deref(), Some("l2"));
    assert_eq!(next_lane(&middle, Step::Previous).as_deref(), Some("l0"));
}

#[test]
fn should_not_step_past_the_ends_or_without_the_lane() {
    let first = item("l0", Status::Backlog);
    let last = item("l3", Status::Done);
    let lost = item("gone", Status::Todo);
    let empty = OpenItem { lanes: Vec::new(), ..item("l1", Status::Todo) };

    assert_eq!(next_lane(&first, Step::Previous), None);
    assert_eq!(next_lane(&last, Step::Next), None);
    for step in [Step::Next, Step::Previous] {
        assert_eq!(next_lane(&lost, step), None);
        assert_eq!(next_lane(&empty, step), None);
    }
}

#[test]
fn should_leave_the_step_commands_out_at_the_ends() {
    let mut at_end = context(true, false);
    at_end.item = Some(item("l3", Status::Done));
    let mut at_start = context(true, false);
    at_start.item = Some(item("l0", Status::Backlog));

    let end = available(&at_end);
    let start = available(&at_start);

    assert!(!end.iter().any(|c| c.title == "Move OB-12 to Next Lane"));
    assert!(end.iter().any(|c| c.title == "Move OB-12 to Previous Lane"));
    assert!(!start.iter().any(|c| c.title == "Move OB-12 to Previous Lane"));
    assert!(start.iter().any(|c| c.title == "Move OB-12 to Next Lane"));
}

#[test]
fn should_mark_done_into_the_first_done_lane_unless_already_done() {
    let mut two = item("l1", Status::Todo);
    two.lanes.push(lane("l4", "Shipped", Status::Done));
    let none = OpenItem { lanes: lanes()[..3].to_vec(), ..item("l1", Status::Todo) };

    assert_eq!(done_lane(&two).as_deref(), Some("l3"));
    assert_eq!(done_lane(&item("l3", Status::Done)), None);
    assert_eq!(done_lane(&none), None);
}
