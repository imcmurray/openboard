//! Checks of the Filters, Display, settings and theme spec through the public API.

use openboard_web::display::{DISPLAY_KEY, Display};
use openboard_web::filters::{self, Filters};
use openboard_web::model::{Kind, Label, Priority, Project, Task};
use openboard_web::spaces::Scope;
use openboard_web::theme::ThemeDraft;
use serde_json::{Value, json};

const SAMPLES: &str = include_str!("../../samples/sample-data.json");

/// The OB project of the sample data, as the core wrote it.
fn ob_json() -> Value {
    let data: Value = serde_json::from_str(SAMPLES).expect("the sample data is JSON");
    let projects = data["projects"].as_array().expect("the samples list projects");
    projects.iter().find(|project| project["key"] == "OB").expect("the OB sample").clone()
}

fn ob() -> Project {
    serde_json::from_value(ob_json()).expect("a project")
}

fn task(priority: &str, label_ids: &[&str]) -> Task {
    let sent = json!({
        "id": "t1", "project_id": "p1", "lane_id": "l1", "number": 1, "title": "Task", "status": "todo",
        "priority": priority, "sort_order": 1, "created_at": 1, "kind": "bug", "label_ids": label_ids
    });
    serde_json::from_value(sent).expect("a task")
}

#[test]
fn should_pass_any_chosen_priority_and_any_shared_label() {
    let mut filters = Filters::default();
    filters.toggle_priority(Priority::High);
    filters.toggle_priority(Priority::Low);
    assert!(filters.matches(&task("low", &[])));
    assert!(!filters.matches(&task("medium", &[])));

    filters.toggle_label("a");
    filters.toggle_label("b");

    assert!(filters.matches(&task("low", &["x", "b"])));
    assert!(!filters.matches(&task("low", &["x"])));
    assert!(!filters.matches(&task("low", &[])));
}

#[test]
fn should_store_filters_and_scope_under_the_documented_names() {
    let mut filters = Filters::default();
    filters.toggle_kind(Kind::Bug);
    filters.toggle_priority(Priority::High);
    filters.toggle_label("a");

    let stored = filters::to_stored(&filters, Some(&Scope::Module("m".to_string())));

    let read: Value = serde_json::from_str(&stored).expect("JSON");
    let wanted = json!({ "kinds": ["bug"], "priorities": ["high"], "labels": ["a"], "module": "m", "label": null });
    assert_eq!(read, wanted);
}

#[test]
fn should_keep_the_known_words_beside_unknown_ones() {
    let stored = r#"{"kinds":["epic","bug","bug"],"priorities":["huge","low"],"labels":["a","a",4]}"#;

    let (read, scope) = filters::from_stored(Some(stored));

    assert_eq!(read.kinds, [Kind::Bug]);
    assert_eq!(read.priorities, [Priority::Low]);
    assert_eq!(read.labels, ["a"]);
    assert_eq!(scope, None);
}

#[test]
fn should_store_display_with_one_key_per_field() {
    let stored: Value = serde_json::from_str(&Display::default().to_stored()).expect("JSON");

    assert_eq!(stored.as_object().map(|fields| fields.len()), Some(10));
    assert_eq!(DISPLAY_KEY, "openboard.display");
}

#[test]
fn should_keep_the_display_defaults_for_fields_of_the_wrong_type() {
    for text in ["", "[]", "3", r#"{"show_id":"no","density":1,"done_window":"year"}"#] {
        assert_eq!(Display::from_stored(Some(text)), Display::default(), "{text}");
    }
}

#[test]
fn should_write_the_ob_sample_in_the_shape_the_core_wrote_it() {
    let written = ob().to_json();

    assert_eq!(written, ob_json());
}

#[test]
fn should_start_a_theme_draft_with_whole_clamped_numbers() {
    let mut project = ob();
    project.theme_intensity = 150.0;
    project.theme_grain = 12.6;

    let draft = ThemeDraft::from_project(&project);

    assert_eq!((draft.intensity, draft.grain), (100, 13));
}

#[test]
fn should_read_a_label_with_or_without_its_project_and_order() {
    let full = json!({ "id": "l", "name": "Bug", "color": "red", "project_id": "p", "sort_order": 2 });
    let short = json!({ "id": "l", "name": "Bug", "color": "red" });

    let full: Label = serde_json::from_value(full).expect("a label");
    let short: Label = serde_json::from_value(short).expect("a label");

    assert_eq!((full.project_id.as_str(), full.sort_order), ("p", 2));
    assert_eq!((short.project_id.as_str(), short.sort_order), ("", 0));
}

/// A mark in a menu item's generated content would be read as part of its name.
#[test]
fn should_keep_the_menu_marks_out_of_the_item_names() {
    let css = include_str!("../style.css");

    for mark in ["✓", "▸", "▾"] {
        let content = format!("content: \"{mark}\"");
        let silent = format!("content: \"{mark}\" / \"\";");
        let rules: Vec<&str> = css.lines().filter(|line| line.contains(&content)).collect();

        assert!(!rules.is_empty(), "no rule draws {mark}");
        assert!(rules.iter().all(|rule| rule.contains(&silent)), "{rules:?}");
    }
}
