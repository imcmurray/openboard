//! 📝 The New Work Item form's draft: its defaults, what a change of project keeps, and the calls that
//! follow `create_task`.

use std::collections::BTreeSet;

use crate::model::{Edit, Kind, Label, Lane, Module, Priority, Status, Task};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub project_id: String,
    /// "" when the project has no lanes.
    pub lane_id: String,
    pub title: String,
    pub notes: String,
    pub kind: Kind,
    pub priority: Priority,
    /// "" for none; else YYYY-MM-DD as the date input gives it.
    pub due_date: String,
    /// In the project's label order.
    pub label_ids: Vec<String>,
    pub module_id: Option<String>,
    /// "" for Nobody.
    pub assignee: String,
    /// Whether the person picked the assignee. Until they do, it follows the project's lead.
    pub assignee_chosen: bool,
}

/// The item a new one is linked to: "Create Linked Item" fills the form from it, and the new item's
/// id is added to its notes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub task_id: String,
    /// The linked item's own project.
    pub source_project_id: String,
    /// "OB-7".
    pub shown_id: String,
    pub title: String,
    /// The project the new item goes in (the form starts there).
    pub project_id: String,
}

impl Link {
    /// The new item's notes: a line naming this item, which the notes show as a link to it.
    pub fn notes(&self) -> String {
        format!("For {}", self.shown_id)
    }
}

/// `notes` with a checklist line for the linked item `shown_id` added at the end, so it can be
/// ticked once that item is done. Its id in the notes opens it.
pub fn with_link_line(notes: &str, shown_id: &str, title: &str) -> String {
    let line = format!("- [ ] {shown_id} {}", title.trim());
    let kept = notes.trim_end();
    if kept.is_empty() { line } else { format!("{kept}\n\n{line}") }
}

/// The first lane (in the given order) whose status is To Do; else the first lane; else None.
pub fn default_lane(lanes: &[Lane]) -> Option<String> {
    lanes.iter().find(|lane| lane.status == Status::Todo).or_else(|| lanes.first()).map(|lane| lane.id.clone())
}

/// What still has to be set on an item `create_task` made.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct FollowUps {
    /// Field edits for one `update_task_from`; empty = no call.
    pub edits: Vec<Edit>,
    /// Some = call `set_task_labels` with these ids.
    pub label_ids: Option<Vec<String>>,
    /// Some = call `set_task_assignee` with this name.
    pub assignee: Option<String>,
}

impl Draft {
    /// A blank draft for `project_id`: default lane, Task, no priority, `module_id` as given.
    pub fn new(project_id: &str, lanes: &[Lane], module_id: Option<String>) -> Draft {
        Draft {
            project_id: project_id.to_string(),
            lane_id: default_lane(lanes).unwrap_or_default(),
            title: String::new(),
            notes: String::new(),
            kind: Kind::Task,
            priority: Priority::None,
            due_date: String::new(),
            label_ids: Vec::new(),
            module_id,
            assignee: String::new(),
            assignee_chosen: false,
        }
    }

    /// A draft for an item linked to `link`, in its project: the linked item's title, and notes
    /// naming it.
    pub fn linked(link: &Link) -> Draft {
        Draft { title: link.title.clone(), notes: link.notes(), ..Draft::new(&link.project_id, &[], None) }
    }

    /// The same draft moved to another project: its default lane, and only the labels and module that
    /// project has.
    pub fn for_project(&self, project_id: &str, lanes: &[Lane], labels: &[Label], modules: &[Module]) -> Draft {
        let moved = Draft { project_id: project_id.to_string(), lane_id: String::new(), ..self.clone() };
        moved.fitted(lanes, labels, modules)
    }

    /// The draft with what its project no longer has dropped: a missing lane becomes the default one.
    pub fn fitted(&self, lanes: &[Lane], labels: &[Label], modules: &[Module]) -> Draft {
        let mut draft = self.clone();
        if !lanes.iter().any(|lane| lane.id == draft.lane_id) {
            draft.lane_id = default_lane(lanes).unwrap_or_default();
        }
        draft.label_ids.retain(|id| labels.iter().any(|label| &label.id == id));
        draft.module_id = draft.module_id.filter(|id| modules.iter().any(|module| &module.id == id));
        draft
    }

    /// The draft with its project's lead (None for nobody) as the assignee, unless the person picked
    /// one themselves.
    pub fn led_by(&self, lead: Option<String>) -> Draft {
        let mut draft = self.clone();
        if !draft.assignee_chosen {
            draft.assignee = lead.unwrap_or_default();
        }
        draft
    }

    /// The draft with an assignee the person picked: it no longer follows the lead.
    pub fn assigned(&self, name: &str) -> Draft {
        Draft { assignee: name.to_string(), assignee_chosen: true, ..self.clone() }
    }

    /// Title not blank after trim and a lane chosen.
    pub fn can_create(&self) -> bool {
        !self.title.trim().is_empty() && !self.lane_id.is_empty()
    }

    /// The title as sent to `create_task`.
    pub fn title_to_send(&self) -> String {
        self.title.trim().to_string()
    }

    /// After a "Create more" success: title, notes and due date cleared; everything else kept.
    pub fn cleared_for_more(&self) -> Draft {
        Draft { title: String::new(), notes: String::new(), due_date: String::new(), ..self.clone() }
    }

    /// What must change on `created` (the `create_task` answer) to match the draft.
    pub fn follow_ups(&self, created: &Task) -> FollowUps {
        let data = &created.data;
        let mut edits = Vec::new();
        if self.notes != data.notes {
            edits.push(Edit::Notes(self.notes.clone()));
        }
        if self.kind != data.kind {
            edits.push(Edit::Kind(self.kind));
        }
        if self.priority != data.priority {
            edits.push(Edit::Priority(self.priority));
        }
        if !self.due_date.is_empty() && data.due_date.as_ref() != Some(&self.due_date) {
            edits.push(Edit::Due(Some(self.due_date.clone())));
        }
        if self.module_id.is_some() && self.module_id != data.module_id {
            edits.push(Edit::Module(self.module_id.clone()));
        }
        let wanted: BTreeSet<&String> = self.label_ids.iter().collect();
        let had: BTreeSet<&String> = data.label_ids.iter().collect();
        let label_ids = (!wanted.is_empty() && wanted != had).then(|| self.label_ids.clone());
        let assignee = (!self.assignee.is_empty() && self.assignee != data.assignee).then(|| self.assignee.clone());
        FollowUps { edits, label_ids, assignee }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link() -> Link {
        Link {
            task_id: "t7".into(),
            source_project_id: "p1".into(),
            shown_id: "OB-7".into(),
            title: "Printer setup".into(),
            project_id: "p2".into(),
        }
    }

    #[test]
    fn should_fill_a_linked_draft_from_the_item_it_links_to() {
        let draft = Draft::linked(&link());
        assert_eq!((draft.project_id.as_str(), draft.title.as_str()), ("p2", "Printer setup"));
        assert_eq!(draft.notes, "For OB-7");
    }

    #[test]
    fn should_follow_the_project_lead_until_someone_is_picked() {
        let draft = Draft::new("p1", &[], None).led_by(Some("Sam".into()));
        assert_eq!(draft.assignee, "Sam");
        assert_eq!(draft.led_by(None).assignee, "");

        let picked = draft.assigned("");
        assert_eq!(picked.led_by(Some("Lee".into())).assignee, "");
        assert_eq!(draft.assigned("Lee").for_project("p2", &[], &[], &[]).led_by(Some("Ana".into())).assignee, "Lee");
    }

    #[test]
    fn should_add_the_new_item_as_a_checklist_line_at_the_end() {
        assert_eq!(with_link_line("", "WEB-14", " Port "), "- [ ] WEB-14 Port");
        assert_eq!(with_link_line("Call vendor\n\n", "WEB-14", "Port"), "Call vendor\n\n- [ ] WEB-14 Port");
    }
}
