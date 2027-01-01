//! Checks of the Team page spec through the public API, with the UI wiring, CSS and docs read as text.

use std::collections::HashMap;

use openboard_web::model::{Role, Task, Teammate};
use openboard_web::team::{TeamSummary, reassign, summary};
use openboard_web::team_view::{
    DonePeriod, Part, SHOWN, TeamView, done_empty, done_note, heading, rows_button, rows_shown, storage_key,
};
use openboard_web::time::ago;
use serde_json::{Value, json};

const PEOPLE: &str = include_str!("../src/ui/people.rs");
const STATE: &str = include_str!("../src/ui/mod.rs");
const STYLE: &str = include_str!("../style.css");
const TEAM_DOC: &str = include_str!("../../docs/web/02-home-my-work-team.md");
const START_DOC: &str = include_str!("../../docs/web/01-getting-started.md");
const LOOK_DOC: &str = include_str!("../../docs/web/08-look-and-themes.md");
const AGENTS: &str = include_str!("../../AGENTS.md");

const NOW: i64 = 1_797_105_339_621;
const MONTH_START: i64 = 1_796_108_400_000;
const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;

/// A task with `fields` over the defaults.
fn task(id: &str, fields: Value) -> Task {
    let mut json = json!({
        "id": id, "project_id": "p1", "lane_id": "l1", "number": 1, "title": id, "status": "todo",
        "priority": "none", "sort_order": 1, "created_at": 1, "kind": "task"
    });
    for (name, value) in fields.as_object().expect("fields are an object") {
        json[name] = value.clone();
    }
    serde_json::from_value(json).expect("a task")
}

fn done(id: &str, assignee: &str, at: i64) -> Task {
    task(id, json!({ "status": "done", "assignee": assignee, "completed_at": at }))
}

fn teammate(name: &str) -> Teammate {
    Teammate { name: name.to_string(), role: Role::Member, level: None }
}

fn summed(team: &[Teammate], tasks: &[Task], since: i64) -> TeamSummary {
    summary(team, tasks, NOW, since, "2026-12-12", &HashMap::new())
}

fn ids(tasks: &[Task]) -> Vec<&str> {
    tasks.iter().map(|task| task.data.id.as_str()).collect()
}

/// The text from `start` up to the next `end`.
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).unwrap_or_else(|| panic!("{start} is missing"));
    let rest = &text[from..];
    let to = rest[start.len()..].find(end).unwrap_or_else(|| panic!("{end} is missing after {start}"));
    &rest[..start.len() + to]
}

// Criterion 5
#[test]
fn should_offer_four_periods_with_the_week_as_default() {
    let titles: Vec<&str> = DonePeriod::ALL.into_iter().map(DonePeriod::title).collect();

    assert_eq!(titles, ["Last 7 days", "Last 14 days", "Last 30 days", "This month"]);
    assert_eq!(DonePeriod::ALL.map(DonePeriod::word), ["7", "14", "30", "month"]);
    assert_eq!(DonePeriod::default(), DonePeriod::Week);
    for period in DonePeriod::ALL {
        assert_eq!(DonePeriod::from_word(period.word()), Some(period));
    }
    assert_eq!(DonePeriod::from_word("9"), None);
    assert_eq!(DonePeriod::from_word(""), None);
}

// Criterion 6
#[test]
fn should_start_each_period_where_it_says() {
    let starts = DonePeriod::ALL.map(|period| period.since(NOW, MONTH_START));

    assert_eq!(starts, [NOW - 7 * DAY, NOW - 14 * DAY, NOW - 30 * DAY, MONTH_START]);
}

// Criterion 7
#[test]
fn should_count_done_items_from_the_start_of_every_period_newest_first() {
    for period in DonePeriod::ALL {
        let since = period.since(NOW, MONTH_START);
        let tasks = [
            done("edge", "Sam Lee", since),
            done("early", "Sam Lee", since - 1),
            done("new", "Sam Lee", NOW),
            task("unstamped", json!({ "status": "done", "assignee": "Sam Lee" })),
            done("middle", "Sam Lee", since + 1),
        ];

        let summary = summed(&[teammate("Sam Lee")], &tasks, since);

        assert_eq!(ids(&summary.people[0].done), ["new", "middle", "edge"], "{period:?}");
    }
}

// Criterion 8
#[test]
fn should_keep_unassigned_done_items_apart_newest_first() {
    let tasks = [done("older", "", NOW - DAY), done("newer", "", NOW), task("open", json!({}))];

    let summary = summed(&[], &tasks, NOW - 7 * DAY);

    assert_eq!(ids(&summary.unassigned_done), ["newer", "older"]);
    assert_eq!(ids(&summary.unassigned), ["open"]);
}

// Criterion 9
#[test]
fn should_list_someone_off_the_team_only_for_work_in_the_period() {
    let tasks = [
        done("recent", "Alex Kim", NOW - DAY),
        done("old", "Sam Lee", NOW - 8 * DAY),
        task("later", json!({ "status": "backlog", "assignee": "Former Colleague" })),
    ];

    let summary = summed(&[], &tasks, NOW - 7 * DAY);

    let names: Vec<&str> = summary.people.iter().map(|person| person.name.as_str()).collect();
    assert_eq!(names, ["Alex Kim", "Former Colleague"]);
    assert!(summary.people.iter().all(|person| !person.on_team));
}

// Criterion 10
#[test]
fn should_draw_five_rows_until_all_are_asked_for() {
    assert_eq!(SHOWN, 5);
    assert_eq!((rows_shown(12, false), rows_shown(12, true), rows_shown(5, false)), (5, 12, 5));
    assert_eq!((rows_shown(0, false), rows_shown(0, true)), (0, 0));
}

// Criterion 11
#[test]
fn should_name_the_rows_button_after_its_section_and_card() {
    assert_eq!(rows_button(0, false, Part::Doing, "Sam Lee"), None);
    assert_eq!(rows_button(5, true, Part::Doing, "Sam Lee"), None);

    let more = ("and 7 more".to_string(), "and 7 more: In progress, Sam Lee".to_string());
    assert_eq!(rows_button(12, false, Part::Doing, "Sam Lee"), Some(more));
    let fewer = ("Show fewer".to_string(), "Show fewer: In progress, Sam Lee".to_string());
    assert_eq!(rows_button(12, true, Part::Doing, "Sam Lee"), Some(fewer));
    let (text, name) = rows_button(6, false, Part::Open, "Unassigned").expect("a button");
    assert_eq!((text.as_str(), name.as_str()), ("and 1 more", "and 1 more: Open, Unassigned"));
}

// Criterion 12
#[test]
fn should_collapse_one_section_of_one_card() {
    let mut view = TeamView::default();

    view.toggle("Sam Lee", Part::Done);

    assert!(!view.is_open("Sam Lee", Part::Done));
    assert!(view.is_open("Sam Lee", Part::Doing) && view.is_open("Sam Lee", Part::Next));
    assert!(view.is_open("Alex Kim", Part::Done));
    view.toggle("Sam Lee", Part::Done);
    assert_eq!(view, TeamView::default());
}

// Criterion 13
#[test]
fn should_collapse_and_open_a_section_for_everybody() {
    let mut view = TeamView::default();

    view.toggle_all(Part::Done);

    for person in ["Sam Lee", "Someone New", ""] {
        assert!(!view.is_open(person, Part::Done), "{person}");
        assert!(view.is_open(person, Part::Doing), "{person}");
    }
    // One card opens its own; the switch is off, so pressing it opens all and forgets that.
    view.toggle("Sam Lee", Part::Done);
    assert!(!view.all_open(Part::Done));
    view.toggle_all(Part::Done);
    assert_eq!(view, TeamView::default());
    view.toggle_all(Part::Done);
    assert!(!view.is_open("Sam Lee", Part::Done));
}

// Criterion 14
#[test]
fn should_open_everybody_when_one_card_was_collapsed() {
    let mut view = TeamView::default();
    view.toggle("Sam Lee", Part::Done);
    assert!(!view.all_open(Part::Done));

    view.toggle_all(Part::Done);

    assert!(view.all_open(Part::Done));
    assert_eq!(view, TeamView::default());
}

// Criterion 15
#[test]
fn should_close_unassigned_open_only_when_both_kinds_of_open_work_are_off() {
    for (first, second) in [(Part::Doing, Part::Next), (Part::Next, Part::Doing)] {
        let mut view = TeamView::default();
        view.toggle_all(first);
        assert!(view.is_open("", Part::Open));

        view.toggle_all(second);

        assert!(!view.is_open("Sam Lee", Part::Doing) && !view.is_open("Sam Lee", Part::Next));
        assert!(!view.is_open("", Part::Open));
        assert!(view.is_open("Sam Lee", Part::Done) && view.is_open("", Part::Done));
    }
}

// Behaviour 20
#[test]
fn should_clear_the_unassigned_exception_as_the_switches_say() {
    let mut view = TeamView::default();
    view.toggle("", Part::Open);

    view.toggle_all(Part::Doing);
    assert!(!view.is_open("", Part::Open), "one switch off keeps the card's own choice");
    view.toggle_all(Part::Doing);
    assert!(view.is_open("", Part::Open), "turning one on clears it");

    view.toggle_all(Part::Doing);
    view.toggle_all(Part::Next);
    view.toggle("", Part::Open);
    assert!(view.is_open("", Part::Open));
    view.toggle_all(Part::Next);
    view.toggle_all(Part::Next);
    assert!(!view.is_open("", Part::Open), "both off again closes it");
}

// Criterion 16, behaviours 21 and 22
#[test]
fn should_show_rows_for_one_section_or_for_all() {
    let mut view = TeamView::default();
    view.toggle_rows("Sam Lee", Part::Next);
    assert!(view.shows_all("Sam Lee", Part::Next));
    assert!(!view.shows_all("Sam Lee", Part::Done) && !view.shows_all("Alex Kim", Part::Next));
    assert!(!view.all_rows());
    view.toggle_rows("Sam Lee", Part::Next);
    assert_eq!(view, TeamView::default());

    view.toggle("Sam Lee", Part::Done);
    view.toggle_all_rows();
    assert!(view.all_rows() && view.shows_all("Anyone", Part::Open));
    assert!(!view.is_open("Sam Lee", Part::Done), "collapsed sections stay collapsed");
    view.toggle_rows("Alex Kim", Part::Doing);
    assert!(!view.all_rows());
    view.toggle_all_rows();
    assert!(view.all_rows() && view.shows_all("Alex Kim", Part::Doing));
    view.toggle_all_rows();
    assert!(!view.all_rows() && !view.shows_all("Anyone", Part::Open));
    assert!(!view.is_open("Sam Lee", Part::Done));
}

fn every_choice() -> TeamView {
    let mut view = TeamView::from_stored(Some(r#"{"period":"30"}"#));
    view.toggle_all(Part::Next);
    view.toggle_all_rows();
    view.toggle("Sam \"Sammy\" Lee", Part::Done);
    view.toggle("Zoë Ünal", Part::Next);
    view.toggle("", Part::Open);
    view.toggle_rows("", Part::Done);
    view
}

// Criterion 17
#[test]
fn should_read_back_every_stored_choice() {
    let view = every_choice();

    assert_eq!(TeamView::from_stored(Some(&view.to_stored())), view);
}

// Criterion 17
#[test]
fn should_fall_back_field_by_field_on_unreadable_values() {
    for text in [None, Some("{"), Some(""), Some("null"), Some("[1]"), Some(r#"{"period":"year"}"#)] {
        assert_eq!(TeamView::from_stored(text), TeamView::default(), "{text:?}");
    }
    let view = every_choice();
    let stored: Value = serde_json::from_str(&view.to_stored()).expect("JSON");
    for field in stored.as_object().expect("an object").keys() {
        let mut broken = stored.clone();
        broken[field.as_str()] = json!("nonsense");

        let read = TeamView::from_stored(Some(&broken.to_string()));

        assert_ne!(read, TeamView::default(), "a bad {field} lost the other choices");
        assert_ne!(read, view, "{field} wasn't reset");
    }
}

// Criterion 18
#[test]
fn should_keep_each_persons_choices_under_their_own_key() {
    assert_ne!(storage_key("Sam Lee"), storage_key("Alex Kim"));
    assert_eq!(storage_key("Sam Lee"), "openboard.team.Sam Lee");
}

// Criterion 19
#[test]
fn should_say_how_long_ago_without_ever_giving_a_date() {
    let ages = [3 * HOUR, 6 * DAY, 7 * DAY, 30 * DAY, -HOUR];

    let said = ages.map(|age| ago(NOW, NOW - age));

    assert_eq!(said, ["3 h ago", "6 d ago", "7 d ago", "30 d ago", "just now"]);
}

// Criterion 20
#[test]
fn should_name_the_period_in_headings_and_texts() {
    let phrases = ["in the last 7 days", "in the last 14 days", "in the last 30 days", "this month"];
    for (period, phrase) in DonePeriod::ALL.into_iter().zip(phrases) {
        assert_eq!(period.phrase(), phrase);
        assert_eq!(heading(Part::Done, period), format!("Done · {}", period.title()));
        assert_eq!(done_empty(period), format!("Nothing finished {phrase}."));
        assert_eq!(done_note(period), format!("“Done” counts items finished {phrase}, by assignee."));
    }
    assert_eq!(heading(Part::Doing, DonePeriod::Month), "In progress");
    assert_eq!(heading(Part::Next, DonePeriod::Month), "Up next");
    assert_eq!(heading(Part::Open, DonePeriod::Month), "Open");
    assert_eq!(Part::SWITCHES, [Part::Doing, Part::Next, Part::Done]);
}

// Criterion 21
#[test]
fn should_reassign_a_sixth_item_and_a_done_item_like_any_other() {
    let team = [teammate("Sam Lee"), teammate("Alex Kim")];
    let mut tasks: Vec<Task> = (1..=6)
        .map(|n| task(&format!("t{n}"), json!({ "assignee": "Sam Lee", "created_at": n, "number": n })))
        .collect();
    tasks.push(done("finished", "Sam Lee", NOW));
    let summary = summed(&team, &tasks, NOW - 7 * DAY);
    let sixth = &summary.people[0].next[5];
    let finished = &summary.people[0].done[0];

    assert_eq!(reassign(sixth, "Alex Kim", &team).as_deref(), Some("Alex Kim"));
    assert_eq!(reassign(finished, "Alex Kim", &team).as_deref(), Some("Alex Kim"));
    assert_eq!(reassign(finished, "", &team).as_deref(), Some(""));
    assert_eq!(reassign(finished, "Sam Lee", &team), None);
}

// Criterion 22
#[test]
fn should_draw_every_team_row_as_a_draggable_task_row() {
    for gone in ["DoneThisWeek", "DoneEntry", "Done this week", "const SHOWN"] {
        assert!(!PEOPLE.contains(gone), "{gone}");
    }
    let rows = between(PEOPLE, "fn SectionRows(", "fn PersonCard(");
    assert_eq!(rows.matches("<TaskRow ").count(), 1);
    assert!(rows.contains("<TaskRow task=task draggable=true"));
}

// Criterion 23
#[test]
fn should_use_real_buttons_switches_and_a_labelled_select() {
    for class in ["class=\"section-toggle\"", "class=\"button subtle rows-button\""] {
        let at = PEOPLE.find(class).expect(class);
        let opening = &PEOPLE[PEOPLE[..at].rfind("<button").expect("a button")..at];
        assert!(opening.contains("type=\"button\""), "{class}");
        assert!(PEOPLE[at..at + 200].contains("aria-expanded"), "{class}");
    }
    let switch = between(PEOPLE, "fn SectionSwitch(", "fn TeamControls(");
    for wanted in ["type=\"button\"", "role=\"switch\"", "aria-checked"] {
        assert!(switch.contains(wanted), "{wanted}");
    }
    let label = between(PEOPLE, "<label class=\"team-period\">", "</label>");
    assert!(label.contains("\"Done\"") && label.contains("<select"));
    assert!(PEOPLE.contains("role=\"group\"") && PEOPLE.contains("role=\"status\""));
    assert!(PEOPLE.contains("aria-busy"));
}

// Criterion 24
#[test]
fn should_load_the_team_page_into_its_own_list() {
    let reload = between(STATE, "pub fn reload_all_tasks(", "fn refresh(");
    assert!(reload.contains("fetch_team_tasks(period)"));
    assert!(reload.contains("state.take_team_tasks(period, tasks)"));
    assert_eq!(reload.matches("replace(state.all_tasks").count(), 1);
    let take = between(STATE, "fn take_team_tasks(", "fn follow_rename(");
    assert!(take.contains("!= period") && !take.contains("all_tasks"));
    assert!(STATE.contains("api::call::<Vec<Task>>(\"team_tasks\""));
    let drop = between(PEOPLE, "fn drop_on(", "fn DropZone(");
    assert!(drop.contains("team_tasks.update") && !drop.contains("all_tasks"));
    let reassignment = between(PEOPLE, "fn reassignment(", "fn drop_on(");
    assert!(reassignment.contains("team_tasks") && !reassignment.contains("all_tasks"));
}

// Criterion 25
#[test]
fn should_not_redraw_cards_for_a_choice_or_build_collapsed_rows() {
    let cards = between(PEOPLE, "fn TeamCards()", "pub fn TeamPage()");
    assert!(cards.contains("team::summary(") && !cards.contains("state.team_view"));
    let section = between(PEOPLE, "fn Section(", "fn SectionRows(");
    assert!(section.contains("Memo::new") && section.contains("open.get().then(|| view! { <SectionRows"));
    assert!(!section.contains("<TaskRow"));
}

// Behaviour 33
#[test]
fn should_style_the_new_parts_and_drop_the_week_block() {
    assert!(!STYLE.contains(".week"));
    for wanted in [".team-controls", ".section-toggle", ".rows-button", ".row-when"] {
        assert!(STYLE.contains(wanted), "{wanted}");
    }
    assert!(between(STYLE, ".team-controls {", "}").contains("flex-wrap: wrap"));
}

// Criterion 32
#[test]
fn should_document_the_new_team_page() {
    let section = between(TEAM_DOC, "\n## Team", "\n## Organization");
    let mut wanted: Vec<&str> = DonePeriod::ALL.into_iter().map(DonePeriod::title).collect();
    wanted.extend(["and N more", "Show fewer", "Show all cards", "this browser", "assign"]);
    for wanted in wanted {
        assert!(section.contains(wanted), "{wanted}");
    }
    assert!(!TEAM_DOC.contains("Done this week"));
    assert!(START_DOC.contains("Team page"));
    assert!(LOOK_DOC.contains("openboard.team."));
    assert!(AGENTS.contains("team_view.rs") && AGENTS.contains("team_tasks"));
}
