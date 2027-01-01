//! Checks of the New Work Item and Ctrl K command spec (criteria 1 to 13) through the public API.

use openboard_web::address::Tab;
use openboard_web::appearance::{Appearance, Scheme, Surface};
use openboard_web::commands::{
    self, Action, Command, Context, MAX_MATCHES, OpenItem, ProjectRef, ShowAs, available, matches, matching,
};
use openboard_web::draft::{Draft, FollowUps, default_lane};
use openboard_web::model::{Edit, Kind, Label, Lane, Module, Priority, Status, Task};
use serde_json::{Value, json};

fn lane(id: &str, name: &str, status: Status) -> Lane {
    Lane { id: id.to_string(), name: name.to_string(), status, sort_order: 0 }
}

/// Backlog, To Do, In Progress, Done.
fn lanes() -> Vec<Lane> {
    vec![
        lane("l0", "Backlog", Status::Backlog),
        lane("l1", "To Do", Status::Todo),
        lane("l2", "In Progress", Status::Doing),
        lane("l3", "Done", Status::Done),
    ]
}

fn label(id: &str) -> Label {
    serde_json::from_value(json!({ "id": id, "name": id, "color": "red" })).expect("a label")
}

fn module(id: &str) -> Module {
    Module { id: id.to_string(), name: id.to_string(), ..Module::default() }
}

/// A task as `create_task` answers it, plus a field the web app does not know.
fn created_json() -> Value {
    json!({
        "id": "t1", "project_id": "p1", "lane_id": "l1", "number": 23, "title": "Item", "notes": "",
        "status": "todo", "priority": "none", "due_date": null, "sort_order": 1, "created_at": 1,
        "completed_at": null, "commit_id": "abc1234", "commit_date": "2026-01-01T00:00:00+00:00",
        "label_ids": [], "kind": "task", "cycle_id": "c1", "module_id": null, "archived_at": null,
        "agent": "", "agent_session": "", "assignee": "", "a_field_added_later": 7
    })
}

fn task(json: Value) -> Task {
    serde_json::from_value(json).expect("a task")
}

/// A draft with every field set.
fn full_draft() -> Draft {
    Draft {
        title: "Item".to_string(),
        notes: "From the gate".to_string(),
        kind: Kind::Bug,
        priority: Priority::Urgent,
        due_date: "2026-12-24".to_string(),
        label_ids: vec!["a".to_string()],
        module_id: Some("m1".to_string()),
        assignee: "Sam Lee".to_string(),
        ..Draft::new("p1", &lanes(), None)
    }
}

#[test]
fn should_default_to_the_first_to_do_lane() {
    let mut two = lanes();
    two.push(lane("l4", "Later", Status::Todo));

    assert_eq!(default_lane(&two), Some("l1".to_string()));
}

#[test]
fn should_default_to_the_first_lane_without_a_to_do_one_and_to_none_without_lanes() {
    let no_todo = [lane("d", "Doing", Status::Doing), lane("z", "Done", Status::Done)];

    assert_eq!(default_lane(&no_todo), Some("d".to_string()));
    assert_eq!(default_lane(&[]), None);
}

#[test]
fn should_start_a_blank_draft() {
    let draft = Draft::new("p1", &lanes(), Some("m1".to_string()));

    let blank = Draft {
        project_id: "p1".to_string(),
        lane_id: "l1".to_string(),
        title: String::new(),
        notes: String::new(),
        kind: Kind::Task,
        priority: Priority::None,
        due_date: String::new(),
        label_ids: Vec::new(),
        module_id: Some("m1".to_string()),
        assignee: String::new(),
        assignee_chosen: false,
    };
    assert_eq!(draft, blank);
}

#[test]
fn should_not_create_without_a_lane() {
    let mut draft = Draft::new("p1", &[], None);
    draft.title = "Item".to_string();

    assert_eq!(draft.lane_id, "");
    assert!(!draft.can_create());
}

#[test]
fn should_need_a_title_that_is_not_blank_and_send_it_trimmed() {
    let mut draft = Draft::new("p1", &lanes(), None);
    assert!(!draft.can_create());
    draft.title = "   ".to_string();
    assert!(!draft.can_create());

    draft.title = "  x ".to_string();

    assert!(draft.can_create());
    assert_eq!(draft.title_to_send(), "x");
}

#[test]
fn should_keep_what_the_other_project_allows() {
    let mut draft = full_draft();
    draft.label_ids = vec!["a".to_string(), "b".to_string(), "c".to_string()];
    let other = [lane("n0", "Later", Status::Backlog), lane("n1", "Next", Status::Todo)];

    let moved = draft.for_project("p2", &other, &[label("a"), label("c")], &[module("m2")]);

    let wanted = Draft {
        project_id: "p2".to_string(),
        lane_id: "n1".to_string(),
        label_ids: vec!["a".to_string(), "c".to_string()],
        module_id: None,
        ..draft
    };
    assert_eq!(moved, wanted);
}

#[test]
fn should_keep_a_module_the_other_project_has() {
    let moved = full_draft().for_project("p2", &lanes(), &[], &[module("m1")]);

    assert_eq!(moved.module_id, Some("m1".to_string()));
    assert!(moved.label_ids.is_empty());
}

#[test]
fn should_have_no_lane_in_a_project_without_lanes() {
    let moved = full_draft().for_project("p2", &[], &[], &[]);

    assert_eq!(moved.lane_id, "");
    assert!(!moved.can_create());
}

#[test]
fn should_keep_the_chosen_lane_on_reload_and_fall_back_when_it_is_gone() {
    let mut draft = full_draft();
    draft.lane_id = "l2".to_string();

    let same = draft.fitted(&lanes(), &[label("a")], &[module("m1")]);
    let without: Vec<Lane> = lanes().into_iter().filter(|lane| lane.id != "l2").collect();
    let dropped = draft.fitted(&without, &[], &[]);

    assert_eq!(same, draft);
    assert_eq!(dropped, Draft { lane_id: "l1".to_string(), label_ids: Vec::new(), module_id: None, ..draft });
}

#[test]
fn should_clear_only_title_notes_and_due_date_for_one_more() {
    let draft = full_draft();

    let next = draft.cleared_for_more();

    let wanted = Draft { title: String::new(), notes: String::new(), due_date: String::new(), ..draft };
    assert_eq!(next, wanted);
}

#[test]
fn should_need_no_follow_up_for_a_title_only_draft() {
    let mut draft = Draft::new("p1", &lanes(), None);
    draft.title = "Item".to_string();

    assert_eq!(draft.follow_ups(&task(created_json())), FollowUps::default());
}

#[test]
fn should_follow_a_full_draft_in_order() {
    let follow = full_draft().follow_ups(&task(created_json()));

    let edits = vec![
        Edit::Notes("From the gate".to_string()),
        Edit::Kind(Kind::Bug),
        Edit::Priority(Priority::Urgent),
        Edit::Due(Some("2026-12-24".to_string())),
        Edit::Module(Some("m1".to_string())),
    ];
    assert_eq!(follow.edits, edits);
    assert_eq!(follow.label_ids, Some(vec!["a".to_string()]));
    assert_eq!(follow.assignee, Some("Sam Lee".to_string()));
}

#[test]
fn should_skip_fields_the_new_task_already_has() {
    let mut draft = full_draft();
    draft.label_ids = vec!["a".to_string(), "b".to_string()];
    let mut json = created_json();
    json["notes"] = json!("From the gate");
    json["kind"] = json!("bug");
    json["priority"] = json!("urgent");
    json["due_date"] = json!("2026-12-24");
    json["module_id"] = json!("m1");
    json["label_ids"] = json!(["b", "a"]);
    json["assignee"] = json!("Sam Lee");

    assert_eq!(draft.follow_ups(&task(json)), FollowUps::default());
}

#[test]
fn should_send_the_task_as_it_arrived_and_as_edited() {
    let created = task(created_json());

    let arguments = created.edited_arguments(&[
        Edit::Notes("n".to_string()),
        Edit::Kind(Kind::Feature),
        Edit::Priority(Priority::High),
        Edit::Due(Some("2026-12-24".to_string())),
        Edit::Module(Some("m1".to_string())),
    ]);

    let mut edited = created_json();
    edited["notes"] = json!("n");
    edited["kind"] = json!("feature");
    edited["priority"] = json!("high");
    edited["due_date"] = json!("2026-12-24");
    edited["module_id"] = json!("m1");
    assert_eq!(arguments, json!({ "base": created_json(), "task": edited }));
}

#[test]
fn should_clear_due_date_and_module_with_null_in_the_edited_task_only() {
    let mut json = created_json();
    json["due_date"] = json!("2026-12-24");
    json["module_id"] = json!("m1");

    let arguments = task(json.clone()).edited_arguments(&[Edit::Due(None), Edit::Module(None)]);

    assert_eq!(arguments["base"], json);
    assert_eq!(arguments["task"]["due_date"], Value::Null);
    assert_eq!(arguments["task"]["module_id"], Value::Null);
    assert_eq!(arguments["task"]["commit_id"], json!("abc1234"));
}

#[test]
fn should_send_base_equal_to_task_without_edits() {
    let arguments = task(created_json()).edited_arguments(&[]);

    assert_eq!(arguments, json!({ "base": created_json(), "task": created_json() }));
}

fn project(id: &str, name: &str, key: &str) -> ProjectRef {
    ProjectRef { id: id.to_string(), name: name.to_string(), key: key.to_string() }
}

/// OB-12, in To Do at Medium, assigned to Ian.
fn open_item() -> OpenItem {
    OpenItem {
        task_id: "t12".to_string(),
        project_id: "p1".to_string(),
        shown_id: "OB-12".to_string(),
        lane_id: "l1".to_string(),
        status: Status::Todo,
        priority: Priority::Medium,
        assignee: "Ian".to_string(),
        pinned: false,
        lanes: lanes(),
    }
}

fn context(admin: bool) -> Context {
    let ob = project("p1", "Openboard", "OB");
    Context {
        admin,
        project_page: Some(ob.clone()),
        current_project_id: Some("p1".to_string()),
        projects: vec![ob, project("p2", "Website", "WEB")],
        team: vec!["Ian".to_string(), "Sam Lee".to_string()],
        appearance: Appearance { surface: Surface::Glass, scheme: Scheme::System },
        item: Some(open_item()),
        sidebar_hidden: false,
        sort: None,
    }
}

fn titles(commands: &[Command]) -> Vec<&str> {
    commands.iter().map(|command| command.title.as_str()).collect()
}

fn named(title: &str) -> Command {
    let all = available(&context(true));
    all.into_iter().find(|command| command.title == title).unwrap_or_else(|| panic!("no command {title}"))
}

#[test]
fn should_list_every_admin_command_in_order_with_its_action() {
    let all = available(&context(true));

    let id = || "t12".to_string();
    let p1 = || "p1".to_string();
    let move_to = |lane: &str| Action::MoveTo { task_id: id(), lane_id: lane.to_string() };
    let priority = |priority| Action::SetPriority { task_id: id(), priority };
    let wanted = [
        ("New Work Item…", Action::NewWorkItem),
        ("New Project…", Action::NewProject),
        ("Go to Home", Action::Home),
        ("Go to My work", Action::MyWork),
        ("Go to Team", Action::Team),
        ("Go to Organization", Action::Organization),
        ("All Projects…", Action::AllProjects),
        ("Go to Overview", Action::OpenTab(Tab::Overview)),
        ("Go to Board", Action::OpenTab(Tab::Board)),
        ("Go to Modules", Action::OpenTab(Tab::Modules)),
        ("Go to Labels", Action::OpenTab(Tab::Labels)),
        ("Archived Items in Openboard", Action::OpenTab(Tab::Archived)),
        ("Show as Board", Action::ShowAs(ShowAs::Board)),
        ("Show as List", Action::ShowAs(ShowAs::List)),
        ("Project Settings for Openboard…", Action::ProjectSettings(p1())),
        ("Edit Theme of Openboard…", Action::EditTheme(p1())),
        ("Rename Openboard", Action::RenameProject),
        ("New Module in Openboard…", Action::NewModule),
        ("Export Openboard", Action::Export(p1())),
        ("Switch to Website", Action::SwitchTo("p2".to_string())),
        ("Mark OB-12 as Done", Action::MarkDone { task_id: id(), lane_id: "l3".to_string() }),
        ("Move OB-12 to Next Lane", move_to("l2")),
        ("Move OB-12 to Previous Lane", move_to("l0")),
        ("Move OB-12 to Backlog", move_to("l0")),
        ("Move OB-12 to In Progress", move_to("l2")),
        ("Move OB-12 to Done", move_to("l3")),
        ("Set OB-12 Priority to None", priority(Priority::None)),
        ("Set OB-12 Priority to Low", priority(Priority::Low)),
        ("Set OB-12 Priority to High", priority(Priority::High)),
        ("Set OB-12 Priority to Urgent", priority(Priority::Urgent)),
        ("Assign OB-12 to Sam Lee", Action::Assign { task_id: id(), name: "Sam Lee".to_string() }),
        ("Unassign OB-12", Action::Unassign(id())),
        ("Rename OB-12", Action::Rename(id())),
        ("Copy OB-12", Action::CopyId("OB-12".to_string())),
        ("Archive OB-12", Action::Archive(id())),
        (
            "New Item in Openboard Linked to OB-12…",
            Action::CreateLinked { task_id: id(), project_id: "p1".to_string() },
        ),
        ("New Item in Website Linked to OB-12…", Action::CreateLinked { task_id: id(), project_id: "p2".to_string() }),
        ("Pin OB-12", Action::Pin(id())),
        ("Delete OB-12…", Action::Delete(id())),
        ("Move OB-12 to Project Website", Action::MoveToProject { task_id: id(), project_id: "p2".to_string() }),
        ("Use Solid", Action::Surface(Surface::Solid)),
        ("Theme: Light", Action::Scheme(Scheme::Light)),
        ("Theme: Dark", Action::Scheme(Scheme::Dark)),
        ("Hide Sidebar", Action::ToggleSidebar),
        ("Keyboard Shortcuts", Action::Shortcuts),
    ];
    let got: Vec<(&str, Action)> = all.iter().map(|c| (c.title.as_str(), c.action.clone())).collect();
    assert_eq!(got, wanted);
}

#[test]
fn should_leave_admin_commands_out_for_a_member() {
    let member = available(&context(false));

    // Members rename work items, but not projects.
    let only = "New Project…|Go to Organization|Project Settings for |Edit Theme of |Rename Openboard|New Module in |Pin |Unpin |Delete ";
    for start in only.split('|') {
        assert!(!titles(&member).iter().any(|title| title.starts_with(start)), "{start}");
    }
    // Exporting is open to members, as in the Project options menu and on the server.
    assert!(titles(&member).iter().any(|title| title.starts_with("Export ")));
    // So is a linked item, which takes only create_task and update_task_from.
    assert!(titles(&member).contains(&"New Item in Website Linked to OB-12…"));
    let handoff = matching(member.clone(), "hand off website");
    assert_eq!(titles(&handoff), ["New Item in Website Linked to OB-12…"]);
    let settings = matching(member, "settings");
    assert!(!titles(&settings).iter().any(|title| title.starts_with("Project Settings for")));
}

#[test]
fn should_offer_unpin_for_a_pinned_item() {
    let mut pinned = context(true);
    pinned.item = Some(OpenItem { pinned: true, ..open_item() });

    let all = available(&pinned);

    assert!(titles(&all).contains(&"Unpin OB-12"));
    assert!(!titles(&all).contains(&"Pin OB-12"));
}

#[test]
fn should_leave_project_page_commands_out_off_a_project_page() {
    let mut away = context(true);
    away.project_page = None;

    let all = available(&away);

    let page_only = ["Go to Overview", "Go to Board", "Show as ", "Archived Items", "Project Settings", "Export "];
    for start in page_only {
        assert!(!titles(&all).iter().any(|title| title.starts_with(start)), "{start}");
    }
    assert!(titles(&all).contains(&"Switch to Openboard"));
    assert!(titles(&all).contains(&"Switch to Website"));
}

#[test]
fn should_not_offer_a_switch_to_the_project_page_showing() {
    let all = available(&context(false));

    assert!(!titles(&all).contains(&"Switch to Openboard"));
    assert!(titles(&all).contains(&"Switch to Website"));
}

#[test]
fn should_have_no_item_commands_without_an_open_item() {
    let mut closed = context(true);
    closed.item = None;

    let all = available(&closed);

    assert!(!titles(&all).iter().any(|title| title.contains("OB-12")));
}

#[test]
fn should_not_offer_what_the_open_item_already_is() {
    let all = available(&context(true));

    let got = titles(&all);
    for absent in ["Move OB-12 to To Do", "Set OB-12 Priority to Medium", "Assign OB-12 to Ian"] {
        assert!(!got.contains(&absent), "{absent}");
    }
    assert!(got.contains(&"Unassign OB-12"));
}

#[test]
fn should_not_offer_unassign_for_an_unassigned_item() {
    let mut free = context(false);
    free.item = Some(OpenItem { assignee: String::new(), ..open_item() });

    let all = available(&free);

    assert!(!titles(&all).contains(&"Unassign OB-12"));
    assert!(titles(&all).contains(&"Assign OB-12 to Ian"));
}

#[test]
fn should_not_offer_mark_done_for_a_done_item_or_without_a_done_lane() {
    let mut done = context(true);
    done.item = Some(OpenItem { lane_id: "l3".to_string(), status: Status::Done, ..open_item() });
    let mut nowhere = context(true);
    let open_lanes: Vec<Lane> = lanes().into_iter().filter(|lane| lane.status != Status::Done).collect();
    nowhere.item = Some(OpenItem { lanes: open_lanes, ..open_item() });

    for context in [done, nowhere] {
        assert!(!titles(&available(&context)).contains(&"Mark OB-12 as Done"));
    }
}

#[test]
fn should_leave_out_the_appearance_in_effect() {
    let mut solid = context(false);
    solid.appearance = Appearance { surface: Surface::Solid, scheme: Scheme::Dark };

    let all = available(&solid);

    let got = titles(&all);
    let last = ["Use Glass", "Theme: System", "Theme: Light", "Hide Sidebar", "Keyboard Shortcuts"];
    assert!(got.ends_with(&last), "{got:?}");
    assert!(!got.contains(&"Use Solid") && !got.contains(&"Theme: Dark"));
}

#[test]
fn should_give_new_work_item_its_shortcut_only_when_there_is_a_project() {
    assert_eq!(named("New Work Item…").shortcut, Some("N"));
    let mut empty = context(true);
    empty.projects.clear();
    empty.project_page = None;
    empty.item = None;

    let all = available(&empty);

    assert!(!titles(&all).contains(&"New Work Item…"));
    assert!(titles(&all).contains(&"New Project…"));
}

#[test]
fn should_match_word_prefixes_in_any_case() {
    let yes = [
        ("Go to Overview", "go overview"),
        ("Go to Overview", "GO OVER"),
        ("New Work Item…", "new work"),
        ("New Work Item…", "create"),
        ("New Work Item…", ""),
        ("Set OB-12 Priority to High", "priority high"),
        ("Archive OB-12", "ob-12 archive"),
        ("Switch to Website", "web"),
        ("Go to Board", "openboard board"),
    ];
    for (title, query) in yes {
        assert!(matches(&named(title), query), "{query} should match {title}");
    }
    let no = [
        ("Go to Overview", "verview"),
        ("Set OB-12 Priority to Urgent", "priority high"),
        ("Go to Overview", "go nothing"),
    ];
    for (title, query) in no {
        assert!(!matches(&named(title), query), "{query} should not match {title}");
    }
}

#[test]
fn should_cap_a_typed_query_and_keep_the_order() {
    let all = available(&context(true));
    let every: Vec<Command> = all.iter().filter(|command| matches(command, "ob")).cloned().collect();
    assert!(every.len() > MAX_MATCHES);

    let got = matching(all, "ob");

    assert_eq!(MAX_MATCHES, 8);
    assert_eq!(got, every[..MAX_MATCHES]);
}

#[test]
fn should_list_everything_for_a_blank_query() {
    let all = available(&context(true));

    assert_eq!(matching(all.clone(), ""), all);
    assert_eq!(matching(all.clone(), "   "), all);
    assert!(all.len() > commands::MAX_MATCHES);
}

#[test]
fn should_put_set_high_first_for_an_urgent_item() {
    let mut urgent = context(true);
    urgent.item = Some(OpenItem { priority: Priority::Urgent, ..open_item() });

    let found = matching(available(&urgent), "priority high");

    let wanted = Action::SetPriority { task_id: "t12".to_string(), priority: Priority::High };
    assert_eq!(found.first().map(|command| &command.action), Some(&wanted));
}

#[test]
fn should_find_the_command_the_gate_types_first() {
    for (query, title) in [
        ("new work", "New Work Item…"),
        ("go overview", "Go to Overview"),
        ("priority high", "Set OB-12 Priority to High"),
    ] {
        let found = matching(available(&context(true)), query);
        assert_eq!(titles(&found).first(), Some(&title), "{query}");
    }
}

#[test]
fn should_offer_an_admin_to_move_the_open_item_to_another_project() {
    let action = named("Move OB-12 to Project Website").action;
    assert_eq!(action, Action::MoveToProject { task_id: "t12".to_string(), project_id: "p2".to_string() });
    let titles_for_members = available(&context(false));
    assert!(!titles_for_members.iter().any(|command| command.title.starts_with("Move OB-12 to Project")));
    assert!(!titles(&available(&context(true))).contains(&"Move OB-12 to Project Openboard"));
}
