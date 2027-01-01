//! 🔐 Which store methods each role may call.
//!
//! Members get a fixed list, so a method added to the store later stays admin-only until it's added
//! here. They work on items; project setup (lanes, labels, modules, settings, the shared pins),
//! deleting, importing, and agent claims stay with admins.

use crate::team::Role;

const MEMBER_METHODS: &[&str] = &[
    "projects",
    "labels",
    "lanes",
    "modules",
    "cycles",
    "pins",
    "project_people",
    "tasks",
    "team_tasks",
    "archived_tasks",
    "task_history",
    "task_activity",
    "task_arrivals",
    "task_assignments",
    "search",
    "search_tasks",
    "data_version",
    "export_json",
    "export_project_json",
    "create_task",
    "update_task",
    "update_task_from",
    "move_task",
    "set_task_status",
    "set_task_labels",
    "set_task_assignee",
    "set_task_device",
    "add_task_devices",
    "remove_task_device",
    "device_tasks",
    "device_names",
    "set_checklist_item",
    "revert_change",
    "item_links",
    "create_item_link",
    "delete_item_link",
    "blocked_task_ids",
    "set_reminder",
    "clear_reminder",
    "add_reminder_note",
    "delete_reminder_note",
    "reminders",
    "dismiss_reminder",
    "snooze_reminder",
    "archive_task",
    "restore_task",
];

pub fn allows(role: Role, method: &str) -> bool {
    match role {
        Role::Admin => true,
        Role::Member => MEMBER_METHODS.contains(&method),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_let_a_member_work_on_items() {
        for method in [
            "tasks",
            "team_tasks",
            "create_task",
            "update_task",
            "move_task",
            "archive_task",
            "task_history",
            "task_activity",
            "task_arrivals",
            "task_assignments",
            "set_task_assignee",
            "set_task_device",
            "add_task_devices",
            "remove_task_device",
            "device_tasks",
            "device_names",
            "set_checklist_item",
            "revert_change",
            "item_links",
            "create_item_link",
            "delete_item_link",
            "blocked_task_ids",
            "project_people",
            "set_reminder",
            "clear_reminder",
            "add_reminder_note",
            "delete_reminder_note",
            "reminders",
            "dismiss_reminder",
            "snooze_reminder",
        ] {
            assert!(allows(Role::Member, method), "{method}");
        }
    }

    #[test]
    fn should_keep_setup_deleting_and_importing_from_a_member() {
        for method in [
            "create_project",
            "delete_project",
            "save_project_settings",
            "delete_task",
            "create_lane",
            "delete_lane",
            "create_label",
            "import_json",
            "pin_item",
            "claim_task",
            "move_task_to_project",
            "set_project_people",
            "fire_reminders",
        ] {
            assert!(!allows(Role::Member, method), "{method}");
        }
    }

    #[test]
    fn should_keep_project_settings_labels_and_the_theme_from_a_member() {
        for method in [
            "update_project",
            "save_project_settings",
            "create_label",
            "update_label",
            "delete_label",
            "suggest_project_key",
        ] {
            assert!(!allows(Role::Member, method), "{method}");
        }
    }

    #[test]
    fn should_keep_an_unknown_method_from_a_member() {
        assert!(!allows(Role::Member, "a_method_added_later"));
    }

    #[test]
    fn should_let_an_admin_call_anything() {
        assert!(allows(Role::Admin, "delete_project"));
        assert!(allows(Role::Admin, "import_json"));
    }
}
