//! 🔎 The Filters menu: what the board and list are narrowed to by type, priority, labels and device
//! type, and how a project's filters are kept for the session.

use serde_json::{Value, json};

use crate::devices::{self, DeviceType};
use crate::model::{Kind, Label, Priority, Task};
use crate::spaces::Scope;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    /// Kept in `Kind::ALL` order, no duplicates.
    pub kinds: Vec<Kind>,
    /// Kept in `Priority::ALL` order, no duplicates.
    pub priorities: Vec<Priority>,
    /// Label ids, in the order chosen, no duplicates.
    pub labels: Vec<String>,
    /// Device type labels, in the order chosen, no duplicates.
    pub device_types: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Type,
    Priority,
    Labels,
    DeviceType,
}

/// A filter as the header shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chip {
    pub section: Section,
    /// "Type: Bug, Feature".
    pub text: String,
    /// The name of the button that removes it.
    pub clear: &'static str,
}

/// A priority as menus, fields and chips name it ("None", where a card's icon says "No priority").
pub fn priority_name(priority: Priority) -> &'static str {
    if priority == Priority::None { "None" } else { priority.title() }
}

/// Adds `value` or takes it out, keeping the order of `all`.
fn toggle<T: Copy + PartialEq>(chosen: &mut Vec<T>, all: &[T], value: T) {
    let had = chosen.contains(&value);
    *chosen = all.iter().copied().filter(|one| if *one == value { !had } else { chosen.contains(one) }).collect();
}

impl Filters {
    pub fn is_empty(&self) -> bool {
        self.active_count() == 0
    }

    /// AND across sections, OR within one; an empty section passes everything. The device type
    /// section needs the server's types: see `matches_device`.
    pub fn matches(&self, task: &Task) -> bool {
        (self.kinds.is_empty() || self.kinds.contains(&task.data.kind))
            && (self.priorities.is_empty() || self.priorities.contains(&task.data.priority))
            && (self.labels.is_empty() || task.data.label_ids.iter().any(|id| self.labels.contains(id)))
    }

    /// Passes everything when no device type is chosen.
    pub fn matches_device(&self, task: &Task, types: &[DeviceType]) -> bool {
        self.device_types.is_empty()
            || task.data.devices.iter().any(|device| {
                devices::type_of(types, device)
                    .is_some_and(|label| self.device_types.iter().any(|chosen| chosen == label))
            })
    }

    pub fn toggle_device_type(&mut self, label: &str) {
        if self.device_types.iter().any(|chosen| chosen == label) {
            self.device_types.retain(|chosen| chosen != label);
        } else {
            self.device_types.push(label.to_string());
        }
    }

    /// Drops labels the setting no longer has; true if anything was dropped.
    pub fn retain_device_types(&mut self, types: &[DeviceType]) -> bool {
        let before = self.device_types.len();
        self.device_types.retain(|chosen| types.iter().any(|kind| &kind.label == chosen));
        self.device_types.len() != before
    }

    pub fn toggle_kind(&mut self, kind: Kind) {
        toggle(&mut self.kinds, &Kind::ALL, kind);
    }

    pub fn toggle_priority(&mut self, priority: Priority) {
        toggle(&mut self.priorities, &Priority::ALL, priority);
    }

    pub fn toggle_label(&mut self, label_id: &str) {
        if self.labels.iter().any(|id| id == label_id) {
            self.labels.retain(|id| id != label_id);
        } else {
            self.labels.push(label_id.to_string());
        }
    }

    pub fn clear(&mut self, section: Section) {
        match section {
            Section::Type => self.kinds.clear(),
            Section::Priority => self.priorities.clear(),
            Section::Labels => self.labels.clear(),
            Section::DeviceType => self.device_types.clear(),
        }
    }

    /// Number of non-empty sections (0..=4).
    pub fn active_count(&self) -> usize {
        [self.kinds.is_empty(), self.priorities.is_empty(), self.labels.is_empty(), self.device_types.is_empty()]
            .into_iter()
            .filter(|empty| !empty)
            .count()
    }

    /// Drops label ids not in `labels`; true if anything was dropped.
    pub fn retain_labels(&mut self, labels: &[Label]) -> bool {
        let before = self.labels.len();
        self.labels.retain(|id| labels.iter().any(|label| &label.id == id));
        self.labels.len() != before
    }

    /// One chip per non-empty section, in Type, Priority, Labels, Device type order. Label names come from
    /// `labels`; unknown ids are skipped.
    pub fn chips(&self, labels: &[Label]) -> Vec<Chip> {
        let kinds = self.kinds.iter().map(|kind| kind.title()).collect::<Vec<_>>();
        let priorities = self.priorities.iter().map(|priority| priority_name(*priority)).collect::<Vec<_>>();
        let names = self
            .labels
            .iter()
            .filter_map(|id| labels.iter().find(|label| &label.id == id))
            .map(|label| label.name.as_str())
            .collect::<Vec<_>>();
        [
            (Section::Type, "Type", "Clear type filter", kinds),
            (Section::Priority, "Priority", "Clear priority filter", priorities),
            (Section::Labels, "Labels", "Clear labels filter", names),
            (
                Section::DeviceType,
                "Device type",
                "Clear device type filter",
                self.device_types.iter().map(String::as_str).collect(),
            ),
        ]
        .into_iter()
        .filter(|(_, _, _, values)| !values.is_empty())
        .map(|(section, title, clear, values)| Chip { section, text: format!("{title}: {}", values.join(", ")), clear })
        .collect()
    }
}

/// The Filters button's badge: active sections plus 1 when a sidebar/Filters scope is set.
pub fn badge_count(filters: &Filters, scope: Option<&Scope>) -> usize {
    filters.active_count() + usize::from(scope.is_some())
}

/// sessionStorage key for a project.
pub fn storage_key(project_id: &str) -> String {
    format!("openboard.filters.{project_id}")
}

/// The filters and scope as JSON.
pub fn to_stored(filters: &Filters, scope: Option<&Scope>) -> String {
    let (module, label) = match scope {
        Some(Scope::Module(id)) => (Some(id), None),
        Some(Scope::Label(id)) => (None, Some(id)),
        None => (None, None),
    };
    let mut stored = json!({
        "kinds": filters.kinds.iter().map(|kind| kind.word()).collect::<Vec<_>>(),
        "priorities": filters.priorities.iter().map(|priority| priority.word()).collect::<Vec<_>>(),
        "labels": filters.labels,
        "module": module,
        "label": label,
    });
    if !filters.device_types.is_empty() {
        stored["device_types"] = json!(filters.device_types);
    }
    stored.to_string()
}

/// Unknown words and malformed JSON are ignored (defaults); never panics.
pub fn from_stored(text: Option<&str>) -> (Filters, Option<Scope>) {
    let stored: Value = text.and_then(|text| serde_json::from_str(text).ok()).unwrap_or(Value::Null);
    let words = |name: &str| {
        stored.get(name).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>()
    };
    let kinds = words("kinds");
    let priorities = words("priorities");
    let mut filters = Filters {
        kinds: Kind::ALL.into_iter().filter(|kind| kinds.contains(&kind.word())).collect(),
        priorities: Priority::ALL.into_iter().filter(|priority| priorities.contains(&priority.word())).collect(),
        labels: Vec::new(),
        device_types: Vec::new(),
    };
    for id in words("labels") {
        if !filters.labels.iter().any(|chosen| chosen == id) {
            filters.labels.push(id.to_string());
        }
    }
    for label in words("device_types") {
        if !filters.device_types.iter().any(|chosen| chosen == label) {
            filters.device_types.push(label.to_string());
        }
    }
    let id = |name: &str| stored.get(name).and_then(Value::as_str).map(str::to_string);
    let scope = id("module").map(Scope::Module).or_else(|| id("label").map(Scope::Label));
    (filters, scope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::task_with;

    #[test]
    fn should_and_across_sections_and_or_within_one() {
        let task = task_with("t1", 1, json!({ "kind": "bug", "priority": "high", "label_ids": ["a"] }));
        let mut filters = Filters::default();
        assert!(filters.matches(&task));

        filters.toggle_kind(Kind::Feature);
        assert!(!filters.matches(&task));
        filters.toggle_kind(Kind::Bug);
        assert!(filters.matches(&task));
        filters.toggle_label("b");
        assert!(!filters.matches(&task));
        filters.toggle_label("a");
        assert!(filters.matches(&task));
        filters.toggle_priority(Priority::Low);
        assert!(!filters.matches(&task));
    }

    #[test]
    fn should_toggle_in_canonical_order() {
        let mut filters = Filters::default();

        filters.toggle_kind(Kind::Feature);
        filters.toggle_kind(Kind::Bug);
        filters.toggle_priority(Priority::Urgent);
        filters.toggle_priority(Priority::None);

        assert_eq!(filters.kinds, [Kind::Bug, Kind::Feature]);
        assert_eq!(filters.priorities, [Priority::None, Priority::Urgent]);
        filters.toggle_kind(Kind::Bug);
        assert_eq!(filters.kinds, [Kind::Feature]);
    }

    fn label(id: &str, name: &str) -> Label {
        serde_json::from_value(json!({ "id": id, "name": name, "color": "blue" })).unwrap()
    }

    /// One choice in each section; the label "gone" is in no project.
    fn every_section() -> Filters {
        Filters {
            kinds: vec![Kind::Bug, Kind::Feature],
            priorities: vec![Priority::None, Priority::High],
            labels: vec!["b".to_string(), "gone".to_string(), "a".to_string()],
            device_types: Vec::new(),
        }
    }

    #[test]
    fn should_keep_labels_in_the_order_chosen_and_drop_one_toggled_twice() {
        let mut filters = Filters::default();

        filters.toggle_label("b");
        filters.toggle_label("a");
        assert_eq!(filters.labels, ["b", "a"]);
        filters.toggle_label("b");

        assert_eq!(filters.labels, ["a"]);
        filters.clear(Section::Labels);
        assert!(filters.is_empty());
    }

    #[test]
    fn should_name_each_chip_and_its_clear_button() {
        let labels = [label("a", "Design"), label("b", "Docs")];

        let chips = every_section().chips(&labels);

        let shown: Vec<(Section, &str, &str)> =
            chips.iter().map(|chip| (chip.section, chip.text.as_str(), chip.clear)).collect();
        assert_eq!(
            shown,
            [
                (Section::Type, "Type: Bug, Feature", "Clear type filter"),
                (Section::Priority, "Priority: None, High", "Clear priority filter"),
                (Section::Labels, "Labels: Docs, Design", "Clear labels filter"),
            ]
        );
        assert!(Filters::default().chips(&labels).is_empty());
    }

    #[test]
    fn should_count_the_active_sections_and_the_scope() {
        let scope = Scope::Module("m1".to_string());

        assert_eq!(badge_count(&Filters::default(), None), 0);
        assert_eq!(badge_count(&Filters::default(), Some(&scope)), 1);
        assert_eq!(badge_count(&every_section(), None), 3);
        assert_eq!(badge_count(&every_section(), Some(&scope)), 4);
    }

    #[test]
    fn should_load_what_it_stored() {
        let filters = every_section();
        for scope in [None, Some(Scope::Module("m1".to_string())), Some(Scope::Label("a".to_string()))] {
            let stored = to_stored(&filters, scope.as_ref());

            assert_eq!(from_stored(Some(&stored)), (filters.clone(), scope));
        }
        assert_eq!(storage_key("p1"), "openboard.filters.p1");
    }

    #[test]
    fn should_give_the_defaults_for_what_it_cannot_read() {
        let nothing = (Filters::default(), None);
        let unknown = r#"{"kinds":["epic",3],"priorities":"high","labels":null,"module":7}"#;

        for text in [None, Some(""), Some("{"), Some("[1]"), Some(unknown)] {
            assert_eq!(from_stored(text), nothing, "{text:?}");
        }
    }

    #[test]
    fn should_filter_by_device_type_and_keep_it() {
        let types = [DeviceType { prefix: "ACME-LT-".into(), label: "Laptop".into() }];
        let laptop = task_with("t1", 1, json!({ "device": "ACME-LT-042" }));
        let other = task_with("t2", 2, json!({ "device": "OTHER-1" }));
        let mut filters = Filters::default();
        assert!(filters.matches_device(&other, &types));

        filters.toggle_device_type("Laptop");
        filters.toggle_device_type("Server");

        assert!(filters.matches_device(&laptop, &types));
        assert!(!filters.matches_device(&other, &types));
        assert_eq!(filters.chips(&[])[0].text, "Device type: Laptop, Server");
        assert_eq!(from_stored(Some(&to_stored(&filters, None))).0, filters);
        assert!(filters.retain_device_types(&types));
        assert_eq!(filters.device_types, ["Laptop"]);
    }

    #[test]
    fn should_drop_the_labels_that_are_gone() {
        let labels = [label("a", "Design"), label("b", "Docs")];
        let mut filters = every_section();

        assert!(filters.retain_labels(&labels));
        assert_eq!(filters.labels, ["b", "a"]);
        assert!(!filters.retain_labels(&labels));
    }
}
