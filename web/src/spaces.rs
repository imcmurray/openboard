//! 🪐 The sidebar's project spaces: the module and label filter, open counts, moving between
//! projects, reordering, swiping, and pins.

use std::collections::HashMap;

use crate::model::{Module, Pin, PinKind, Status, Task};

/// What the board and list are narrowed to, beside the text filter and Mine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    /// A module's id.
    Module(String),
    /// A label's id.
    Label(String),
}

pub fn in_scope(task: &Task, scope: Option<&Scope>) -> bool {
    match scope {
        None => true,
        Some(Scope::Module(id)) => task.data.module_id.as_deref() == Some(id.as_str()),
        Some(Scope::Label(id)) => task.data.label_ids.contains(id),
    }
}

/// Open (status != Done) tasks per module id.
pub fn open_by_module(tasks: &[Task]) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for id in open(tasks).filter_map(|task| task.data.module_id.clone()) {
        *counts.entry(id).or_insert(0) += 1;
    }
    counts
}

/// Open (status != Done) tasks per label id.
pub fn open_by_label(tasks: &[Task]) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for id in open(tasks).flat_map(|task| &task.data.label_ids) {
        *counts.entry(id.clone()).or_insert(0) += 1;
    }
    counts
}

fn open(tasks: &[Task]) -> impl Iterator<Item = &Task> {
    tasks.iter().filter(|task| task.data.status != Status::Done)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Previous,
    Next,
}

/// The id after or before `current` in `order`, wrapping; the first id when `current` is None or
/// not in `order`. None when there is nowhere else to go.
pub fn neighbour(order: &[String], current: Option<&str>, direction: Direction) -> Option<String> {
    let Some(at) = current.and_then(|current| order.iter().position(|id| id == current)) else {
        return order.first().cloned();
    };
    let count = order.len();
    let next = match direction {
        Direction::Next => (at + 1) % count,
        Direction::Previous => (at + count - 1) % count,
    };
    (next != at).then(|| order[next].clone())
}

/// Next when `to` comes after `from` in `order`, Previous when before; None if same or unknown.
pub fn slide_direction(order: &[String], from: Option<&str>, to: &str) -> Option<Direction> {
    let from = order.iter().position(|id| Some(id.as_str()) == from)?;
    let to = order.iter().position(|id| id == to)?;
    match to.cmp(&from) {
        std::cmp::Ordering::Greater => Some(Direction::Next),
        std::cmp::Ordering::Less => Some(Direction::Previous),
        std::cmp::Ordering::Equal => None,
    }
}

/// The index (counted without `dragged`) a move call takes to put `dragged` just before `before`
/// (None = at the end); None when an id is unknown or the order would not change.
pub fn reorder_index(order: &[String], dragged: &str, before: Option<&str>) -> Option<u32> {
    let from = order.iter().position(|id| id == dragged)?;
    let others: Vec<&String> = order.iter().filter(|id| *id != dragged).collect();
    let index = match before {
        Some(before) => others.iter().position(|id| *id == before)?,
        None => others.len(),
    };
    if index == from { None } else { u32::try_from(index).ok() }
}

/// px of deltaX.
pub const SWIPE_THRESHOLD: f64 = 60.0;
/// The gap that ends a gesture.
pub const SWIPE_QUIET_MS: f64 = 250.0;

/// One horizontal-swipe gesture → at most one step.
#[derive(Clone, Debug, Default)]
pub struct Swipe {
    travelled: f64,
    last_event: Option<f64>,
    fired: bool,
}

impl Swipe {
    /// Feed one wheel event. Mostly-vertical events are ignored. Returns Some once per gesture, when
    /// the accumulated `dx` passes the threshold.
    pub fn wheel(&mut self, dx: f64, dy: f64, now_ms: f64) -> Option<Direction> {
        if self.last_event.is_some_and(|last| now_ms - last > SWIPE_QUIET_MS) {
            self.travelled = 0.0;
            self.fired = false;
        }
        self.last_event = Some(now_ms);
        if dy.abs() >= dx.abs() || self.fired {
            return None;
        }
        self.travelled += dx;
        if self.travelled.abs() < SWIPE_THRESHOLD {
            return None;
        }
        self.fired = true;
        Some(if self.travelled > 0.0 { Direction::Next } else { Direction::Previous })
    }
}

#[derive(Clone, Debug, PartialEq)]
// A handful of rows at most, so the size of a task row doesn't matter.
#[allow(clippy::large_enum_variant)]
pub enum PinnedRow {
    Task { pin: Pin, task: Task },
    Module { pin: Pin, module: Module },
}

/// Pins in sort order whose item is loaded; cycle pins and pins of unloaded items are left out.
pub fn pinned_rows(pins: &[Pin], tasks: &[Task], modules: &[Module]) -> Vec<PinnedRow> {
    let mut ordered: Vec<&Pin> = pins.iter().collect();
    ordered.sort_by_key(|pin| pin.sort_order);
    ordered
        .into_iter()
        .filter_map(|pin| match pin.kind {
            PinKind::Task => tasks
                .iter()
                .find(|task| task.data.id == pin.item_id)
                .map(|task| PinnedRow::Task { pin: pin.clone(), task: task.clone() }),
            PinKind::Module => modules
                .iter()
                .find(|module| module.id == pin.item_id)
                .map(|module| PinnedRow::Module { pin: pin.clone(), module: module.clone() }),
            PinKind::Cycle => None,
        })
        .collect()
}

/// Whether `task_id` has a task pin among `pins`.
pub fn is_pinned(pins: &[Pin], task_id: &str) -> bool {
    pins.iter().any(|pin| pin.kind == PinKind::Task && pin.item_id == task_id)
}

/// The localStorage key for a section's fold state.
pub fn fold_key(section: &str) -> String {
    format!("openboard.fold.{section}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{task, task_with};
    use serde_json::json;

    fn order(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    fn pin(id: &str, kind: PinKind, item_id: &str, sort_order: i64) -> Pin {
        Pin { id: id.into(), project_id: "p1".into(), kind, item_id: item_id.into(), sort_order }
    }

    #[test]
    fn should_keep_only_the_scoped_tasks() {
        let tagged = task_with("t1", 1, json!({ "module_id": "m1", "label_ids": ["a", "b"] }));
        let plain = task("t2", "l1", 2, 2);

        assert!(in_scope(&plain, None));
        assert!(in_scope(&tagged, Some(&Scope::Module("m1".into()))));
        assert!(!in_scope(&plain, Some(&Scope::Module("m1".into()))));
        assert!(in_scope(&tagged, Some(&Scope::Label("b".into()))));
        assert!(!in_scope(&plain, Some(&Scope::Label("b".into()))));
    }

    #[test]
    fn should_count_open_tasks_per_module_and_label() {
        let tasks = [
            task_with("t1", 1, json!({ "module_id": "m1", "label_ids": ["a", "b"] })),
            task_with("t2", 2, json!({ "module_id": "m1", "label_ids": ["a"], "status": "done" })),
            task("t3", "l1", 3, 3),
        ];

        assert_eq!(open_by_module(&tasks), HashMap::from([("m1".to_string(), 1)]));
        assert_eq!(open_by_label(&tasks), HashMap::from([("a".to_string(), 1), ("b".to_string(), 1)]));
    }

    #[test]
    fn should_step_between_projects_and_wrap() {
        let projects = order(&["a", "b", "c"]);

        assert_eq!(neighbour(&projects, Some("a"), Direction::Next), Some("b".into()));
        assert_eq!(neighbour(&projects, Some("a"), Direction::Previous), Some("c".into()));
        assert_eq!(neighbour(&projects, Some("c"), Direction::Next), Some("a".into()));
        assert_eq!(neighbour(&projects, None, Direction::Previous), Some("a".into()));
        assert_eq!(neighbour(&projects, Some("x"), Direction::Next), Some("a".into()));
        assert_eq!(neighbour(&order(&["a"]), Some("a"), Direction::Next), None);
        assert_eq!(neighbour(&[], None, Direction::Next), None);
    }

    #[test]
    fn should_slide_towards_the_project_being_opened() {
        let projects = order(&["a", "b"]);

        assert_eq!(slide_direction(&projects, Some("a"), "b"), Some(Direction::Next));
        assert_eq!(slide_direction(&projects, Some("b"), "a"), Some(Direction::Previous));
        assert_eq!(slide_direction(&projects, Some("a"), "a"), None);
        assert_eq!(slide_direction(&projects, Some("a"), "x"), None);
        assert_eq!(slide_direction(&projects, None, "a"), None);
    }

    #[test]
    fn should_give_the_index_counted_without_the_dragged_id() {
        let ids = order(&["a", "b", "c"]);

        assert_eq!(reorder_index(&ids, "a", Some("c")), Some(1));
        assert_eq!(reorder_index(&ids, "c", Some("a")), Some(0));
        assert_eq!(reorder_index(&ids, "a", None), Some(2));
        assert_eq!(reorder_index(&ids, "a", Some("a")), None);
        assert_eq!(reorder_index(&ids, "a", Some("b")), None);
        assert_eq!(reorder_index(&ids, "c", None), None);
        assert_eq!(reorder_index(&ids, "x", None), None);
    }

    #[test]
    fn should_step_once_per_swipe() {
        let mut swipe = Swipe::default();

        assert_eq!(swipe.wheel(40.0, 0.0, 0.0), None);
        assert_eq!(swipe.wheel(40.0, 0.0, 10.0), Some(Direction::Next));
        assert_eq!(swipe.wheel(200.0, 0.0, 20.0), None);
        assert_eq!(swipe.wheel(-70.0, 0.0, 500.0), Some(Direction::Previous));
    }

    #[test]
    fn should_ignore_mostly_vertical_wheel_events() {
        let mut swipe = Swipe::default();

        for time in 0..10 {
            assert_eq!(swipe.wheel(50.0, 80.0, f64::from(time)), None);
        }
    }

    #[test]
    fn should_list_loaded_pins_in_order() {
        let tasks = [task("t1", "l1", 1, 1)];
        let modules = [Module { id: "m1".into(), name: "Board".into(), ..Default::default() }];
        let pins = [
            pin("3", PinKind::Task, "t1", 3),
            pin("1", PinKind::Module, "m1", 1),
            pin("2", PinKind::Cycle, "c1", 2),
            pin("4", PinKind::Task, "missing", 0),
        ];

        assert_eq!(
            pinned_rows(&pins, &tasks, &modules),
            vec![
                PinnedRow::Module { pin: pins[1].clone(), module: modules[0].clone() },
                PinnedRow::Task { pin: pins[0].clone(), task: tasks[0].clone() },
            ]
        );
    }

    #[test]
    fn should_know_which_tasks_are_pinned() {
        let pins = [pin("1", PinKind::Task, "t1", 1), pin("2", PinKind::Module, "t2", 2)];

        assert!(is_pinned(&pins, "t1"));
        assert!(!is_pinned(&pins, "t2"));
    }

    #[test]
    fn should_name_a_sections_fold_key() {
        assert_eq!(fold_key("modules"), "openboard.fold.modules");
    }
}
