//! Device names in the web app (spec acceptance criteria 15-17), through the public API.

use openboard_web::devices::{
    DeviceTasks, DeviceType, MAX_DEVICE_NAME, MAX_TASK_DEVICES, TypedNames, checked, counts_text, labels, read_typed,
    split_names, type_of,
};
use openboard_web::filters::{Filters, Section, badge_count, from_stored, to_stored};
use openboard_web::model::{Change, Kind, Me, Priority, Task, undoable};
use serde_json::{Value, json};

const BAD_CHARACTERS: &str = "A device name can use only letters (A to Z), digits and hyphens.";
const TOO_LONG: &str = "A device name is at most 63 characters.";

fn task(fields: Value) -> Task {
    let mut value = json!({
        "id": "t1", "project_id": "p1", "lane_id": "l1", "number": 1, "title": "Screen flickers",
        "status": "todo", "priority": "high", "kind": "bug", "sort_order": 1, "created_at": 1_700_000_000_000_i64,
        "label_ids": ["a"],
    });
    for (name, field) in fields.as_object().unwrap() {
        value[name] = field.clone();
    }
    serde_json::from_value(value).expect("a task as the core writes it")
}

fn kind(prefix: &str, label: &str) -> DeviceType {
    DeviceType { prefix: prefix.into(), label: label.into() }
}

fn types() -> Vec<DeviceType> {
    vec![kind("ACME-LT-", "Laptop"), kind("ACME-PC-", "Desktop"), kind("ACME-SR-", "Server")]
}

fn passes(filters: &Filters, task: &Task) -> bool {
    filters.matches(task) && filters.matches_device(task, &types())
}

#[test]
fn checked_gives_the_same_results_and_messages_as_the_store() {
    assert_eq!(MAX_DEVICE_NAME, 63);
    assert_eq!(checked("  acme-lt-042 "), Ok("ACME-LT-042".into()));
    assert_eq!(checked("Acme-LT-042"), Ok("ACME-LT-042".into()));
    assert_eq!(checked(""), Ok(String::new()));
    assert_eq!(checked("   "), Ok(String::new()));
    assert_eq!(checked("-ACME-"), Ok("-ACME-".into()));
    assert_eq!(checked(&format!("  {}  ", "a".repeat(63))), Ok("A".repeat(63)));
    assert_eq!(checked(&"a".repeat(64)), Err(TOO_LONG));
    for bad in ["ACME LT", "ACME_LT", "ACME.LT", "ÄCME", "ACME\tLT", "ACME\u{7}LT", "ＡＣＭＥ"] {
        assert_eq!(checked(bad), Err(BAD_CHARACTERS), "{bad:?}");
    }
    // The character check comes first.
    assert_eq!(checked(&"_".repeat(70)), Err(BAD_CHARACTERS));
    assert_eq!(checked(&"é".repeat(40)), Err(BAD_CHARACTERS));
}

#[test]
fn types_follow_the_longest_prefix_in_any_case() {
    let types = [kind("ACME-", "Other"), kind("ACME-LT-", "Laptop"), kind("ACME-NB-", "Laptop")];
    assert_eq!(type_of(&types, "acme-lt-042"), Some("Laptop"));
    assert_eq!(type_of(&types, "ACME-PC-1"), Some("Other"));
    assert_eq!(type_of(&types, "ZED-1"), None);
    assert_eq!(type_of(&types, "ACM"), None);
    assert_eq!(type_of(&types, ""), None);
    assert_eq!(type_of(&[], "ACME-LT-042"), None);
    assert_eq!(labels(&types), ["Other", "Laptop"]);
    assert_eq!(counts_text(3, 5), "3 open · 5 closed");
    assert_eq!(counts_text(0, 0), "0 open · 0 closed");
}

#[test]
fn reads_the_server_answers() {
    let me: Me = serde_json::from_value(json!({ "name": "Grace", "role": "member" })).unwrap();
    assert!(me.device_types.is_empty());
    let me: Me = serde_json::from_value(json!({
        "name": "Grace", "role": "member", "device_types": [{ "prefix": "ACME-LT-", "label": "Laptop" }]
    }))
    .unwrap();
    assert_eq!(me.device_types, [kind("ACME-LT-", "Laptop")]);

    assert_eq!(task(json!({})).data.device, "");
    assert_eq!(task(json!({ "device": "ACME-LT-042" })).data.device, "ACME-LT-042");

    let listed: DeviceTasks = serde_json::from_value(json!({
        "device": "ACME-LT-042", "open": 1, "done": 0, "tasks": [task_value()]
    }))
    .unwrap();
    assert_eq!((listed.open, listed.done, listed.tasks[0].data.device.as_str()), (1, 0, "ACME-LT-042"));
}

fn task_value() -> Value {
    json!({
        "id": "t1", "project_id": "p1", "lane_id": "l1", "number": 1, "title": "Screen flickers",
        "status": "todo", "priority": "none", "kind": "task", "sort_order": 1, "created_at": 1,
        "device": "ACME-LT-042",
    })
}

#[test]
fn the_device_type_filter_is_or_within_and_and_across() {
    let laptop = task(json!({ "device": "ACME-LT-042" }));
    let server = task(json!({ "device": "acme-sr-1" }));
    let desktop = task(json!({ "device": "ACME-PC-007" }));
    let unknown = task(json!({ "device": "ZED-1" }));
    let none = task(json!({}));

    let mut filters = Filters::default();
    for item in [&laptop, &server, &desktop, &unknown, &none] {
        assert!(passes(&filters, item));
    }
    filters.toggle_device_type("Laptop");
    filters.toggle_device_type("Server");
    assert_eq!(filters.device_types, ["Laptop", "Server"]);
    assert!(passes(&filters, &laptop) && passes(&filters, &server));
    for item in [&desktop, &unknown, &none] {
        assert!(!passes(&filters, item), "{}", item.data.device);
    }

    filters.toggle_kind(Kind::Bug);
    filters.toggle_priority(Priority::High);
    filters.toggle_label("a");
    assert!(passes(&filters, &laptop));
    filters.toggle_label("a");
    filters.toggle_label("b");
    assert!(!passes(&filters, &laptop));

    filters.toggle_device_type("Laptop");
    assert_eq!(filters.device_types, ["Server"]);
}

#[test]
fn the_device_type_chip_badge_and_clear() {
    let mut filters = Filters::default();
    assert!(filters.is_empty());
    filters.toggle_device_type("Laptop");
    filters.toggle_device_type("Server");
    assert!(!filters.is_empty());
    assert_eq!(badge_count(&filters, None), 1);

    let chips = filters.chips(&[]);
    assert_eq!(chips.len(), 1);
    assert_eq!(
        (chips[0].section, chips[0].text.as_str(), chips[0].clear),
        (Section::DeviceType, "Device type: Laptop, Server", "Clear device type filter")
    );

    filters.toggle_kind(Kind::Bug);
    assert_eq!(badge_count(&filters, None), 2);
    assert_eq!(filters.chips(&[]).last().unwrap().section, Section::DeviceType);

    filters.clear(Section::DeviceType);
    assert!(filters.device_types.is_empty());
    assert_eq!(filters.kinds, [Kind::Bug]);
}

#[test]
fn the_device_type_filter_is_stored_only_when_chosen_and_stale_labels_are_dropped() {
    let keys = |text: &str| {
        let value: Value = serde_json::from_str(text).unwrap();
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    let mut filters = Filters::default();
    assert_eq!(keys(&to_stored(&filters, None)), ["kinds", "label", "labels", "module", "priorities"]);
    assert!(from_stored(Some(r#"{"kinds":["bug"],"labels":[]}"#)).0.device_types.is_empty());

    filters.toggle_device_type("Server");
    filters.toggle_device_type("Laptop");
    let stored = to_stored(&filters, None);
    assert_eq!(keys(&stored), ["device_types", "kinds", "label", "labels", "module", "priorities"]);
    assert_eq!(from_stored(Some(&stored)).0, filters);

    assert!(!filters.retain_device_types(&types()));
    assert!(filters.retain_device_types(&[kind("ACME-LT-", "Laptop")]));
    assert_eq!(filters.device_types, ["Laptop"]);
    assert!(filters.retain_device_types(&[]));
    assert!(filters.is_empty());
}

#[test]
fn history_reads_and_undoes_device_changes() {
    let change = |old: &str, new: &str, seq: i64| -> Change {
        serde_json::from_value(json!({
            "at": 1, "field": "device", "old_value": old, "new_value": new, "actor": "Sam Lee", "seq": seq
        }))
        .unwrap()
    };
    assert_eq!(change("", "ACME-LT-042", 1).describe(), "Device: ACME-LT-042");
    assert_eq!(change("ACME-LT-042", "ACME-PC-007", 2).describe(), "Device: ACME-LT-042 → ACME-PC-007");
    assert_eq!(change("ACME-LT-042", "", 3).describe(), "Device: ACME-LT-042 → none");
    let history = [change("ACME-PC-007", "", 3), change("ACME-LT-042", "ACME-PC-007", 2)];
    assert_eq!(undoable(&history), [true, false]);
}

fn saved(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

fn numbered(range: std::ops::RangeInclusive<usize>) -> Vec<String> {
    range.map(|n| format!("ACME-{n}")).collect()
}

const TOO_MANY: &str = "An item can have at most 50 devices.";

// Several devices: criterion 18.
#[test]
fn split_names_splits_on_commas_and_white_space() {
    assert_eq!(
        split_names("ACME-1, ACME-2 ACME-3\nACME-4\tACME-5,,"),
        ["ACME-1", "ACME-2", "ACME-3", "ACME-4", "ACME-5"]
    );
    assert_eq!(split_names("ACME-1\r\nACME-2\r\n"), ["ACME-1", "ACME-2"]);
    assert!(split_names("").is_empty());
    assert!(split_names(" , \n").is_empty());
}

// Criterion 19, items 24 and 25.
#[test]
fn read_typed_sorts_valid_saved_and_refused_names() {
    let typed = read_typed("acme-1, ACME_2\nACME-3 acme-1", &saved(&["ACME-3"]));
    assert_eq!(typed.add, ["ACME-1"]);
    assert_eq!(typed.refusal, Some(format!("Not added: ACME_2. {BAD_CHARACTERS}")));
    assert_eq!(typed.left, "ACME_2");

    let typed = read_typed("ACME_1, ÄCME ACME_1 acme-2", &[]);
    assert_eq!(typed.add, ["ACME-2"]);
    assert_eq!(typed.refusal, Some(format!("Not added: ACME_1, ÄCME. {BAD_CHARACTERS}")));
    assert_eq!(typed.left, "ACME_1, ÄCME");

    for nothing in ["", " , \n", "acme-3 ACME-3"] {
        assert_eq!(read_typed(nothing, &saved(&["ACME-3"])), TypedNames::default(), "{nothing:?}");
    }
}

// Criterion 20.
#[test]
fn read_typed_refuses_long_names_and_names_past_fifty() {
    assert_eq!(MAX_TASK_DEVICES, 50);
    let long = "a".repeat(64);
    let typed = read_typed(&long, &[]);
    assert!(typed.add.is_empty());
    assert_eq!(typed.refusal, Some(format!("Not added: {}…. {TOO_LONG}", "a".repeat(63))));
    assert_eq!(typed.left, long);

    let ten: Vec<String> = (101..=110).map(|n| format!("acme-{n}")).collect();
    let typed = read_typed(&ten.join(" "), &numbered(1..=45));
    assert_eq!(typed.add, numbered(101..=105));
    assert_eq!(typed.refusal, Some(format!("Not added: {}. {TOO_MANY}", ten[5..].join(", "))));
    assert_eq!(typed.left, ten[5..].join(", "));

    let typed = read_typed("ACME-1 ACME-51", &numbered(1..=50));
    assert!(typed.add.is_empty());
    assert_eq!(typed.refusal, Some(format!("Not added: ACME-51. {TOO_MANY}")));

    let typed = read_typed("acme-7 ACME-8", &[]);
    assert_eq!((typed.add, typed.refusal, typed.left), (saved(&["ACME-7", "ACME-8"]), None, String::new()));

    // One sentence pair per reason, in the fixed order whatever order they were typed in.
    let typed = read_typed(&format!("ACME-51, {long}, ACME_X, ACME-50"), &numbered(1..=49));
    assert_eq!(typed.add, ["ACME-51"]);
    assert_eq!(
        typed.refusal,
        Some(format!(
            "Not added: ACME_X. {BAD_CHARACTERS} Not added: {}…. {TOO_LONG} Not added: ACME-50. {TOO_MANY}",
            "a".repeat(63)
        ))
    );
    assert!(typed.left.contains(&long) && typed.left.contains("ACME_X") && typed.left.contains("ACME-50"));
}

// Criterion 21, item 23.
#[test]
fn the_type_filter_looks_at_every_device_and_reads_the_old_field() {
    let mut filters = Filters::default();
    filters.toggle_device_type("Server");
    let second = task(json!({ "device": "ACME-LT-1", "devices": ["ACME-LT-1", "ACME-SR-2"] }));
    let neither = task(json!({ "device": "ACME-LT-1", "devices": ["ACME-LT-1", "ACME-PC-2"] }));
    assert!(passes(&filters, &second));
    assert!(!passes(&filters, &neither));
    assert_eq!(second.data.devices, ["ACME-LT-1", "ACME-SR-2"]);

    for fields in [json!({ "device": "ACME-SR-9" }), json!({ "device": "ACME-SR-9", "devices": [] })] {
        let old = task(fields);
        assert_eq!(old.data.devices, ["ACME-SR-9"]);
        assert!(passes(&filters, &old));
    }
    assert!(task(json!({})).data.devices.is_empty());
    assert!(task(json!({ "device": "" })).data.devices.is_empty());

    let arguments = second.with_priority(Priority::Low).edited_arguments(&[]);
    assert_eq!(arguments["base"]["devices"], json!(["ACME-LT-1", "ACME-SR-2"]));
}

// Criterion 22, item 12.
#[test]
fn undo_is_offered_per_device() {
    let history = |entries: &[(&str, &str, &str)]| -> Vec<Change> {
        entries
            .iter()
            .enumerate()
            .map(|(index, (field, old, new))| {
                serde_json::from_value(json!({
                    "at": 1, "field": field, "old_value": old, "new_value": new, "actor": "Sam Lee",
                    "seq": 100 - index as i64
                }))
                .unwrap()
            })
            .collect()
    };
    // Newest first throughout.
    let added = history(&[("device", "", "ACME-2"), ("device", "", "ACME-1")]);
    assert_eq!(undoable(&added), [true, true]);
    let removed = history(&[("device", "ACME-1", ""), ("device", "", "ACME-2"), ("device", "", "ACME-1")]);
    assert_eq!(undoable(&removed), [true, true, false]);
    let replaced = history(&[
        ("device", "ACME-3", ""),
        ("device", "ACME-1", "ACME-2"),
        ("device", "", "ACME-1"),
        ("device", "", "ACME-2"),
        ("device", "", "ACME-3"),
        ("device", "", "ACME-4"),
    ]);
    assert_eq!(undoable(&replaced), [true, true, false, false, false, true]);
    // A newer entry naming only one of a replacement's two names takes its Undo away.
    let half = history(&[("device", "ACME-2", ""), ("device", "ACME-1", "ACME-2")]);
    assert_eq!(undoable(&half), [true, false]);
    // Other fields keep the newest entry only, and don't affect devices.
    let mixed = history(&[("priority", "low", "high"), ("device", "", "ACME-1"), ("priority", "none", "low")]);
    assert_eq!(undoable(&mixed), [true, true, false]);
}

#[test]
fn saving_another_field_sends_the_device_back_as_it_arrived() {
    let item = task(json!({ "device": "ACME-LT-042" }));
    let arguments = item.with_priority(Priority::Low).edited_arguments(&[]);
    assert_eq!(arguments["base"]["device"], "ACME-LT-042");
}
