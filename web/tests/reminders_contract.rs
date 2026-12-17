//! Reminders round 2 spec, acceptance criteria 18-25, through the public API.

use openboard_web::address::{self, Address, OrgTab};
use openboard_web::model::Change;
use openboard_web::reminders::{
    self, Action, Column, Note, Reminder, Sort, Status, StatusChoice, TableFilter, can_delete_note, notes_count_text,
    project_key, repeat_phrase, summary,
};
use serde_json::{Value, json};

fn reminder(id: &str, fields: Value) -> Reminder {
    let mut value = json!({
        "id": id, "task_id": format!("t-{id}"), "task_key": "WEB-1", "title": "Renew cert",
        "remind_on": "2031-03-12", "person": "Sam Lee", "note": "", "action": "remind",
        "repeat_months": 0, "fired_at": null, "dismissed_at": null, "dismissed_by": "",
        "last_error": null, "created_by": "", "created_at": 1_700_000_000_000_i64,
        "last_fired_at": null, "last_fired_on": null, "snoozed_from": null, "notes": [],
    });
    for (name, field) in fields.as_object().unwrap() {
        value[name] = field.clone();
    }
    serde_json::from_value(value).expect("a reminder as the core writes it")
}

fn ids(rows: &[Reminder]) -> Vec<&str> {
    rows.iter().map(|r| r.id.as_str()).collect()
}

fn fired(id: &str, fields: Value) -> Reminder {
    let mut base = json!({ "fired_at": 1_700_000_100_000_i64, "last_fired_at": 1_700_000_100_000_i64 });
    for (name, field) in fields.as_object().unwrap() {
        base[name] = field.clone();
    }
    reminder(id, base)
}

#[test]
fn summary_text() {
    assert_eq!(summary(None), "Reminder · None");
    let r = reminder("a", json!({ "repeat_months": 12 }));
    assert_eq!(summary(Some(&r)), "Reminder · 2031-03-12 · just remind · Sam Lee · every year");

    let sixty = format!("{}{}", "abcdefghi ".repeat(4), "z".repeat(20));
    assert_eq!(sixty.chars().count(), 60);
    let r = reminder("a", json!({ "note": sixty, "repeat_months": 12 }));
    let text = summary(Some(&r));
    let cut: String = sixty.chars().take(40).collect();
    assert!(text.ends_with(&format!(" · {}…", cut.trim_end())), "{text}");

    let forty = "y".repeat(40);
    let r = reminder("a", json!({ "note": forty }));
    let text = summary(Some(&r));
    assert!(text.ends_with(&format!(" · {forty}")) && !text.contains('…'), "{text}");

    let r = reminder("a", json!({ "action": "reopen" }));
    assert!(summary(Some(&r)).contains("bring the item back"));
    let r = reminder("a", json!({ "action": "copy" }));
    assert!(summary(Some(&r)).contains("create a new item"));
}

#[test]
fn repeat_phrases() {
    let cases =
        [(0, "no repeat"), (1, "every month"), (3, "every 3 months"), (12, "every year"), (24, "every 2 years")];
    for (months, text) in cases {
        assert_eq!(repeat_phrase(months), text);
    }
    assert_eq!(repeat_phrase(18), "every 18 months");
    assert_eq!(repeat_phrase(36), "every 3 years");
}

#[test]
fn statuses() {
    assert_eq!(reminders::status(&reminder("a", json!({}))), Status::Scheduled);
    assert_eq!(reminders::status(&fired("a", json!({}))), Status::Due);
    assert!(reminders::is_due(&fired("a", json!({}))));
    let dismissed = fired("a", json!({ "dismissed_at": 1_700_000_200_000_i64 }));
    assert_eq!(reminders::status(&dismissed), Status::Dismissed);
    assert!(!reminders::is_due(&dismissed));
    let error = fired("a", json!({ "last_error": "boom" }));
    assert_eq!(reminders::status(&error), Status::Error);
    let rearmed = reminder("a", json!({ "dismissed_at": 1_700_000_200_000_i64, "repeat_months": 1 }));
    assert_eq!(reminders::status(&rearmed), Status::Scheduled);
    let titles: Vec<&str> = Status::ALL.iter().map(|s| s.title()).collect();
    assert_eq!(titles, ["Scheduled", "Due", "Dismissed", "Error"]);
}

fn sample() -> Vec<Reminder> {
    vec![
        reminder("a", json!({ "task_key": "WEB-10", "remind_on": "2031-05-01", "person": "Sam Lee" })),
        reminder("b", json!({ "task_key": "WEB-2", "remind_on": "2031-06-01", "person": "Alex", "action": "copy" })),
        fired("c", json!({ "task_key": "OPS-3", "remind_on": "2031-01-01", "person": "Sam Lee" })),
        fired("d", json!({ "task_key": "OPS-4", "remind_on": "2031-02-01", "dismissed_at": 5 })),
    ]
}

#[test]
fn table_filters() {
    let all = sample();
    let sort = Sort::default();
    // Default drops Dismissed; default sort is date ascending.
    assert_eq!(ids(&reminders::table(&all, &TableFilter::default(), sort)), ["c", "a", "b"]);
    let with = |f: TableFilter| reminders::table(&all, &f, sort);
    assert_eq!(ids(&with(TableFilter { status: StatusChoice::All, ..Default::default() })), ["c", "d", "a", "b"]);
    assert_eq!(ids(&with(TableFilter { status: StatusChoice::Only(Status::Dismissed), ..Default::default() })), ["d"]);
    assert_eq!(ids(&with(TableFilter { status: StatusChoice::Only(Status::Due), ..Default::default() })), ["c"]);
    assert_eq!(ids(&with(TableFilter { project: Some("web".into()), ..Default::default() })), ["a", "b"]);
    assert_eq!(ids(&with(TableFilter { person: Some("Alex".into()), ..Default::default() })), ["b"]);
    assert_eq!(ids(&with(TableFilter { action: Some(Action::Copy), ..Default::default() })), ["b"]);
}

#[test]
fn table_sorting() {
    let all = sample();
    let filter = TableFilter { status: StatusChoice::All, ..Default::default() };
    let sort = Sort::default();
    assert_eq!((sort.column, sort.descending), (Column::Date, false));
    let twice = sort.clicked(Column::Date);
    assert!(twice.descending && twice.column == Column::Date);
    assert_eq!(ids(&reminders::table(&all, &filter, twice)), ["b", "a", "d", "c"]);
    let other = twice.clicked(Column::Item);
    assert_eq!((other.column, other.descending), (Column::Item, false));
    // OPS-3, OPS-4, WEB-2, WEB-10
    assert_eq!(ids(&reminders::table(&all, &filter, other)), ["c", "d", "b", "a"]);
    assert_eq!(Column::ALL.len(), 9);
    let titles: Vec<&str> = Column::ALL.iter().map(|c| c.title()).collect();
    assert_eq!(titles, ["Date", "Status", "Item", "Project", "For", "Action", "Repeat", "Label", "Notes"]);
}

#[test]
fn small_helpers() {
    assert_eq!(project_key("WEB-12"), "WEB");
    assert_eq!(project_key("NODASH"), "NODASH");
    assert_eq!(notes_count_text(0), None);
    assert_eq!(notes_count_text(1).as_deref(), Some("· 1 note"));
    assert_eq!(notes_count_text(3).as_deref(), Some("· 3 notes"));
    let note = Note { id: "n".into(), author: "Sam Lee".into(), created_at: 1, body: "x".into() };
    assert!(can_delete_note(&note, "Sam Lee", false));
    assert!(can_delete_note(&note, "Alex", true));
    assert!(!can_delete_note(&note, "Alex", false));
}

#[test]
fn org_addresses() {
    assert_eq!(address::parse("#org/reminders"), Address::OrganizationReminders);
    assert_eq!(address::parse("#org/Reminders/"), Address::OrganizationReminders);
    assert_eq!(address::parse("#org"), Address::Organization);
    assert_eq!(address::parse("#org/other"), Address::Organization);
    assert_eq!(OrgTab::Reminders.hash(), "org/reminders");
    assert_eq!(OrgTab::People.hash(), "org");
    assert_eq!((OrgTab::People.title(), OrgTab::Reminders.title()), ("People", "Reminders"));
}

#[test]
fn history_describes_notes() {
    let change = |new_value: &str| -> Change {
        serde_json::from_value(json!({ "at": 1, "field": "reminder", "new_value": new_value })).unwrap()
    };
    assert_eq!(change("note added: Called the vendor").describe(), "Reminder note added: Called the vendor");
    assert_eq!(change("note removed: Called the vendor").describe(), "Reminder note removed: Called the vendor");
}

#[test]
fn a_reminder_decodes_with_and_without_notes() {
    let mut value = json!({
        "id": "r", "remind_on": "2031-01-01", "person": "Sam", "action": "remind",
    });
    let bare: Reminder = serde_json::from_value(value.clone()).unwrap();
    assert!(bare.notes.is_empty());
    value["notes"] = json!([{ "id": "n", "author": "Sam", "created_at": 5, "body": "hi" }]);
    let with: Reminder = serde_json::from_value(value).unwrap();
    assert_eq!(with.notes.len(), 1);
    assert_eq!(with.notes[0].body, "hi");
}
