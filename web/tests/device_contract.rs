//! Device names in the web app (spec acceptance criteria 15-17), through the public API.

use openboard_web::devices::{DeviceTasks, DeviceType, MAX_DEVICE_NAME, checked, counts_text, labels, type_of};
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

#[test]
fn saving_another_field_sends_the_device_back_as_it_arrived() {
    let item = task(json!({ "device": "ACME-LT-042" }));
    let arguments = item.with_priority(Priority::Low).edited_arguments(&[]);
    assert_eq!(arguments["base"]["device"], "ACME-LT-042");
}
