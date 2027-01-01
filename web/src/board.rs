//! 🗂️ Laying tasks out on the board.

use serde_json::{Value, json};

use crate::model::{Edit, Lane, Module, Priority, Status, Task};

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub lane: Lane,
    pub tasks: Vec<Task>,
}

/// Lanes in board order (Backlog first, then by their order) with their tasks in order.
pub fn columns(lanes: &[Lane], tasks: &[Task]) -> Vec<Column> {
    let mut lanes = lanes.to_vec();
    lanes.sort_by_key(|lane| (lane.status != Status::Backlog, lane.sort_order));
    lanes
        .into_iter()
        .map(|lane| {
            let mut lane_tasks: Vec<Task> = tasks.iter().filter(|task| task.data.lane_id == lane.id).cloned().collect();
            lane_tasks.sort_by_key(|task| task.data.sort_order);
            Column { lane, tasks: lane_tasks }
        })
        .collect()
}

/// The lanes other than Backlog, in board order (by sort_order).
pub fn board_lanes(lanes: &[Lane]) -> Vec<Lane> {
    let mut board: Vec<Lane> = lanes.iter().filter(|lane| lane.status != Status::Backlog).cloned().collect();
    board.sort_by_key(|lane| lane.sort_order);
    board
}

/// The `index` argument `move_lane` takes to move `lane_id` by `offset` places (-1 left, +1 right),
/// counted among board lanes (Backlog not counted, as core's move_lane counts). None when the lane
/// is Backlog, unknown, or would leave the board lanes' range.
pub fn lane_move_index(lanes: &[Lane], lane_id: &str, offset: i32) -> Option<u32> {
    let board = board_lanes(lanes);
    let current = board.iter().position(|lane| lane.id == lane_id)?;
    let index = current.checked_add_signed(offset as isize)?;
    (index < board.len()).then(|| u32::try_from(index).expect("A project holds fewer than 4 billion lanes."))
}

/// Where a deleted lane's tasks go by default (the Mac's laneReceivingTasks): the board lane to its
/// left, else the one to its right, else Backlog. None for Backlog or an unknown lane.
pub fn delete_target(lanes: &[Lane], lane_id: &str) -> Option<String> {
    let board = board_lanes(lanes);
    let current = board.iter().position(|lane| lane.id == lane_id)?;
    current
        .checked_sub(1)
        .and_then(|left| board.get(left))
        .or_else(|| board.get(current + 1))
        .or_else(|| lanes.iter().find(|lane| lane.status == Status::Backlog))
        .map(|lane| lane.id.clone())
}

/// Every other lane of the project in board order (Backlog first): the choices for "move its tasks to".
pub fn other_lanes(lanes: &[Lane], lane_id: &str) -> Vec<Lane> {
    columns(lanes, &[]).into_iter().map(|column| column.lane).filter(|lane| lane.id != lane_id).collect()
}

/// The index `move_task` takes to put `dragged` in `lane_tasks` just before `before`, or at the end
/// when `before` is `None` or not in the lane. The store counts positions with the dragged task left
/// out, so it is left out here too. Dropping a card before itself keeps it where it is.
pub fn drop_index(lane_tasks: &[Task], dragged: &str, before: Option<&str>) -> u32 {
    let own = lane_tasks.iter().position(|task| task.data.id == dragged);
    let others: Vec<&Task> = lane_tasks.iter().filter(|task| task.data.id != dragged).collect();
    let index = match before {
        Some(before) if before == dragged => own.unwrap_or(others.len()),
        Some(before) => others.iter().position(|task| task.data.id == before).unwrap_or(others.len()),
        None => others.len(),
    };
    u32::try_from(index).expect("A lane holds fewer than 4 billion tasks.")
}

/// The row a card sits in when the board is grouped into rows, and what dropping into it sets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowKey {
    /// A person's name; "" is Unassigned.
    Assignee(String),
    /// A module id; None is "No module".
    Module(Option<String>),
    Priority(Priority),
}

impl RowKey {
    /// Whether `task` already has this row's value.
    pub fn holds(&self, task: &Task) -> bool {
        match self {
            RowKey::Assignee(name) => &task.data.assignee == name,
            RowKey::Module(module) => &task.data.module_id == module,
            RowKey::Priority(priority) => task.data.priority == *priority,
        }
    }

    /// `task` with this row's value, as the server will have it after `server_call`.
    pub fn apply(&self, task: &Task) -> Task {
        match self {
            RowKey::Assignee(name) => task.assigned(name),
            RowKey::Module(module) => task.with_module(module.as_deref()),
            RowKey::Priority(priority) => task.with_priority(*priority),
        }
    }

    /// The store call that gives `task` (as loaded, before any move) this row's value.
    pub fn server_call(&self, task: &Task) -> (&'static str, Value) {
        match self {
            RowKey::Assignee(name) => ("set_task_assignee", json!({ "id": task.data.id, "assignee": name })),
            RowKey::Module(module) => ("update_task_from", task.edited_arguments(&[Edit::Module(module.clone())])),
            RowKey::Priority(priority) => ("update_task_from", task.edited_arguments(&[Edit::Priority(*priority)])),
        }
    }

    /// A stable string unique per row across all kinds, for the UI's set of folded rows.
    pub fn key(&self) -> String {
        match self {
            RowKey::Assignee(name) => format!("assignee:{name}"),
            RowKey::Module(module) => format!("module:{}", module.as_deref().unwrap_or_default()),
            RowKey::Priority(priority) => format!("priority:{}", priority.word()),
        }
    }
}

/// Where a dragged card would land: in `lane_id`, before the card `before`, or at the end. With rows,
/// `row` is the row the card is dropped in, whose value it takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub lane_id: String,
    pub before: Option<String>,
    pub row: Option<RowKey>,
}

impl Target {
    pub fn new(lane_id: String, before: Option<String>, row: Option<RowKey>) -> Target {
        Target { lane_id, before, row }
    }
}

/// Whether dropping `dragged` on `target` changes the field its row stands for.
pub fn changes_row(tasks: &[Task], dragged: &str, target: &Target) -> bool {
    let Some(row) = &target.row else { return false };
    tasks.iter().find(|task| task.data.id == dragged).is_some_and(|task| !row.holds(task))
}

/// The rows of a board grouped by module: the modules by `sort_order`, then None ("No module").
pub fn module_rows(modules: &[Module]) -> Vec<Option<String>> {
    let mut sorted: Vec<&Module> = modules.iter().collect();
    sorted.sort_by_key(|module| module.sort_order);
    sorted.into_iter().map(|module| Some(module.id.clone())).chain([None]).collect()
}

/// The rows of a board grouped by priority, most pressing first.
pub fn priority_rows() -> Vec<Priority> {
    vec![Priority::Urgent, Priority::High, Priority::Medium, Priority::Low, Priority::None]
}

/// The rows of a board grouped by assignee: the project's people in their order (lead first), then
/// anyone else with items here by name, then Unassigned (`""`), which is always there to drop on.
pub fn assignee_rows(tasks: &[Task], people: &[String]) -> Vec<String> {
    let mut others: Vec<String> = tasks
        .iter()
        .map(|task| task.data.assignee.clone())
        .filter(|name| !name.is_empty() && !people.contains(name))
        .collect();
    others.sort_by_key(|name| name.to_lowercase());
    others.dedup();
    people.iter().cloned().chain(others).chain([String::new()]).collect()
}

/// The tasks of `lane_id` in board order.
fn lane_tasks(tasks: &[Task], lane_id: &str) -> Vec<Task> {
    let mut lane: Vec<Task> = tasks.iter().filter(|task| task.data.lane_id == lane_id).cloned().collect();
    lane.sort_by_key(|task| task.data.sort_order);
    lane
}

/// Whether dropping `dragged` on `target` would leave it where it is.
pub fn is_noop(tasks: &[Task], dragged: &str, target: &Target) -> bool {
    let Some(task) = tasks.iter().find(|task| task.data.id == dragged) else { return true };
    if task.data.lane_id != target.lane_id || changes_row(tasks, dragged, target) {
        return false;
    }
    let lane = lane_tasks(tasks, &target.lane_id);
    let current = lane.iter().position(|task| task.data.id == dragged).expect("the dragged task is in its lane");
    drop_index(&lane, dragged, target.before.as_deref()) as usize == current
}

/// Where a drop goes in the stored order while the board is sorted. In the card's own lane:
/// `before = Some(dragged)`, so it keeps its place. In another lane: `before = None`, the end.
/// `lane_id` and `row` are kept. An unknown card gets `before = None`.
pub fn stored_target(tasks: &[Task], dragged: &str, target: &Target) -> Target {
    let own_lane = tasks.iter().any(|task| task.data.id == dragged && task.data.lane_id == target.lane_id);
    Target { before: own_lane.then(|| dragged.to_string()), ..target.clone() }
}

/// The tasks as they will be once `dragged` moves to `target`, to show before the server answers:
/// the task takes the lane and its status, and the lane's order is renumbered from 1 as the store
/// does, so the server's answer usually matches what's already on screen. `None` when the
/// task or lane isn't loaded.
pub fn apply_move(tasks: &[Task], lanes: &[Lane], dragged: &str, target: &Target) -> Option<Vec<Task>> {
    let lane = lanes.iter().find(|lane| lane.id == target.lane_id)?;
    let mut moving = tasks.iter().find(|task| task.data.id == dragged)?.clone();
    if let Some(row) = &target.row {
        moving = row.apply(&moving);
    }
    let current = lane_tasks(tasks, &lane.id);
    let index = drop_index(&current, dragged, target.before.as_deref()) as usize;
    let mut order: Vec<Task> = current.into_iter().filter(|task| task.data.id != dragged).collect();
    order.insert(index, moving);
    let placed: Vec<Task> = order
        .into_iter()
        .enumerate()
        .map(|(position, task)| task.moved(&lane.id, lane.status, position as i64 + 1))
        .collect();
    Some(
        tasks
            .iter()
            .filter(|task| task.data.lane_id != lane.id && task.data.id != dragged)
            .cloned()
            .chain(placed)
            .collect(),
    )
}

/// How a card shows its labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelDisplay {
    Each,
    Collapsed(usize),
}

/// Up to two labels show each one; more collapse into one chip.
pub fn label_display(count: usize) -> LabelDisplay {
    if count < 3 { LabelDisplay::Each } else { LabelDisplay::Collapsed(count) }
}

/// The text of the one chip that stands for `count` labels.
pub fn collapsed_label_text(count: usize) -> String {
    format!("{count} labels")
}

/// Tasks whose title or id contains every word of `filter`, ignoring case.
pub fn matches(task: &Task, project_key: &str, filter: &str) -> bool {
    let haystack = format!("{} {}", task.display_id(project_key), task.data.title).to_lowercase();
    filter.split_whitespace().all(|word| haystack.contains(&word.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{task, task_with};
    use serde_json::json;

    fn lane(id: &str, status: Status, sort_order: i64) -> Lane {
        Lane { id: id.into(), name: id.into(), status, sort_order }
    }

    fn ids(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(|task| task.data.id.as_str()).collect()
    }

    fn lane_ids(lanes: &[Lane]) -> Vec<&str> {
        lanes.iter().map(|lane| lane.id.as_str()).collect()
    }

    fn five_lanes() -> [Lane; 5] {
        [
            lane("backlog", Status::Backlog, 0),
            lane("todo", Status::Todo, 1),
            lane("doing", Status::Doing, 2),
            lane("review", Status::Doing, 3),
            lane("done", Status::Done, 4),
        ]
    }

    #[test]
    fn should_list_board_lanes_without_backlog_in_order() {
        let lanes = [lane("done", Status::Done, 3), lane("backlog", Status::Backlog, 0), lane("todo", Status::Todo, 1)];

        assert_eq!(lane_ids(&board_lanes(&lanes)), vec!["todo", "done"]);
    }

    #[test]
    fn should_count_a_lane_move_among_board_lanes() {
        let lanes = five_lanes();

        assert_eq!(lane_move_index(&lanes, "todo", 1), Some(1));
        assert_eq!(lane_move_index(&lanes, "done", -1), Some(2));
    }

    #[test]
    fn should_not_move_a_lane_off_the_board() {
        let lanes = five_lanes();
        let single = [lane("backlog", Status::Backlog, 0), lane("todo", Status::Todo, 1)];

        assert_eq!(lane_move_index(&lanes, "todo", -1), None);
        assert_eq!(lane_move_index(&lanes, "done", 1), None);
        assert_eq!(lane_move_index(&lanes, "backlog", -1), None);
        assert_eq!(lane_move_index(&lanes, "backlog", 1), None);
        assert_eq!(lane_move_index(&lanes, "missing", 1), None);
        assert_eq!(lane_move_index(&single, "todo", -1), None);
        assert_eq!(lane_move_index(&single, "todo", 1), None);
    }

    #[test]
    fn should_give_a_deleted_lanes_tasks_to_a_neighbour_or_backlog() {
        let lanes = five_lanes();
        let single = [lane("backlog", Status::Backlog, 0), lane("todo", Status::Todo, 1)];

        assert_eq!(delete_target(&lanes, "doing").as_deref(), Some("todo"));
        assert_eq!(delete_target(&lanes, "todo").as_deref(), Some("doing"));
        assert_eq!(delete_target(&single, "todo").as_deref(), Some("backlog"));
        assert_eq!(delete_target(&lanes, "backlog"), None);
        assert_eq!(delete_target(&lanes, "missing"), None);
    }

    #[test]
    fn should_list_every_other_lane_with_backlog_first() {
        let lanes = [lane("done", Status::Done, 1), lane("todo", Status::Todo, 0), lane("backlog", Status::Backlog, 9)];

        assert_eq!(lane_ids(&other_lanes(&lanes, "todo")), vec!["backlog", "done"]);
    }

    #[test]
    fn should_put_backlog_first_then_lanes_in_order() {
        let lanes = [lane("done", Status::Done, 2), lane("todo", Status::Todo, 0), lane("backlog", Status::Backlog, 5)];

        let columns = columns(&lanes, &[]);

        let names: Vec<&str> = columns.iter().map(|column| column.lane.id.as_str()).collect();
        assert_eq!(names, vec!["backlog", "todo", "done"]);
    }

    #[test]
    fn should_place_each_task_in_its_lane_in_order() {
        let lanes = [lane("todo", Status::Todo, 0), lane("doing", Status::Doing, 1)];
        let tasks = [task("b", "todo", 2, 1), task("c", "doing", 3, 0), task("a", "todo", 1, 0)];

        let columns = columns(&lanes, &tasks);

        assert_eq!(ids(&columns[0].tasks), vec!["a", "b"]);
        assert_eq!(ids(&columns[1].tasks), vec!["c"]);
    }

    #[test]
    fn should_drop_before_a_card() {
        let lane = [task("a", "l", 1, 0), task("b", "l", 2, 1), task("c", "l", 3, 2)];

        assert_eq!(drop_index(&lane, "x", Some("b")), 1);
        assert_eq!(drop_index(&lane, "x", Some("a")), 0);
    }

    #[test]
    fn should_count_positions_without_the_dragged_card() {
        let lane = [task("a", "l", 1, 0), task("b", "l", 2, 1), task("c", "l", 3, 2)];

        assert_eq!(drop_index(&lane, "a", Some("c")), 1);
        assert_eq!(drop_index(&lane, "a", None), 2);
    }

    #[test]
    fn should_keep_a_card_dropped_before_itself_in_place() {
        let lane = [task("a", "l", 1, 0), task("b", "l", 2, 1), task("c", "l", 3, 2)];

        assert_eq!(drop_index(&lane, "b", Some("b")), 1);
        assert_eq!(drop_index(&lane, "a", Some("a")), 0);
    }

    #[test]
    fn should_drop_at_the_end_of_a_lane() {
        let lane = [task("a", "l", 1, 0)];

        assert_eq!(drop_index(&lane, "x", None), 1);
        assert_eq!(drop_index(&lane, "x", Some("missing")), 1);
        assert_eq!(drop_index(&[], "x", None), 0);
    }

    #[test]
    fn should_collapse_labels_from_three_up() {
        for count in [0, 1, 2] {
            assert_eq!(label_display(count), LabelDisplay::Each, "{count}");
        }
        assert_eq!(label_display(3), LabelDisplay::Collapsed(3));
        assert_eq!(label_display(7), LabelDisplay::Collapsed(7));
        assert_eq!(collapsed_label_text(3), "3 labels");
    }

    #[test]
    fn should_match_every_word_in_title_or_id() {
        let task = task("t", "l", 12, 0);

        assert!(matches(&task, "HELP", ""));
        assert!(matches(&task, "HELP", "help-12"));
        assert!(matches(&task, "HELP", "task 12"));
        assert!(!matches(&task, "HELP", "task printer"));
    }

    fn ids_in(tasks: &[Task], lane_id: &str) -> Vec<String> {
        lane_tasks(tasks, lane_id).into_iter().map(|task| task.data.id).collect()
    }

    fn board() -> (Vec<Lane>, Vec<Task>) {
        let lanes = vec![lane("todo", Status::Todo, 0), lane("doing", Status::Doing, 1)];
        let tasks =
            vec![task("a", "todo", 1, 0), task("b", "todo", 2, 1), task("c", "todo", 3, 2), task("x", "doing", 4, 0)];
        (lanes, tasks)
    }

    fn target(lane_id: &str, before: Option<&str>) -> Target {
        Target { lane_id: lane_id.into(), before: before.map(str::to_string), row: None }
    }

    #[test]
    fn should_assign_a_card_dropped_in_another_persons_row() {
        let (lanes, tasks) = board();
        let mut in_place = target("todo", Some("b"));
        in_place.row = Some(RowKey::Assignee("Sam".into()));

        assert!(!is_noop(&tasks, "a", &in_place));
        let moved = apply_move(&tasks, &lanes, "a", &in_place).unwrap();
        assert_eq!(moved.iter().find(|task| task.data.id == "a").unwrap().data.assignee, "Sam");
        assert!(!changes_row(&moved, "a", &in_place));
    }

    fn row_target(lane_id: &str, before: Option<&str>, row: RowKey) -> Target {
        Target { row: Some(row), ..target(lane_id, before) }
    }

    fn module(id: &str, sort_order: i64) -> Module {
        Module { id: id.into(), name: id.into(), sort_order, ..Default::default() }
    }

    fn find<'a>(tasks: &'a [Task], id: &str) -> &'a Task {
        tasks.iter().find(|task| task.data.id == id).unwrap()
    }

    #[test]
    fn should_list_modules_by_sort_order_then_no_module() {
        let rows = module_rows(&[module("m2", 2), module("m1", 1), module("m3", 3)]);

        assert_eq!(rows, [Some("m1".to_string()), Some("m2".into()), Some("m3".into()), None]);
        assert_eq!(module_rows(&[]), vec![None]);
    }

    #[test]
    fn should_list_every_priority_most_pressing_first() {
        assert_eq!(
            priority_rows(),
            vec![Priority::Urgent, Priority::High, Priority::Medium, Priority::Low, Priority::None]
        );
    }

    #[test]
    fn should_set_the_module_of_a_card_dropped_in_a_module_row() {
        let (lanes, tasks) = board();
        let to_m2 = row_target("todo", Some("b"), RowKey::Module(Some("m2".into())));

        let moved = apply_move(&tasks, &lanes, "a", &to_m2).unwrap();

        assert_eq!(find(&moved, "a").data.module_id.as_deref(), Some("m2"));
        assert!(!changes_row(&moved, "a", &to_m2));
        let cleared = apply_move(&moved, &lanes, "a", &row_target("todo", None, RowKey::Module(None))).unwrap();
        assert_eq!(find(&cleared, "a").data.module_id, None);
    }

    #[test]
    fn should_set_the_priority_and_lane_of_a_card_dropped_in_a_priority_row() {
        let (lanes, tasks) = board();

        let moved =
            apply_move(&tasks, &lanes, "a", &row_target("doing", None, RowKey::Priority(Priority::Urgent))).unwrap();

        assert_eq!(find(&moved, "a").data.priority, Priority::Urgent);
        assert_eq!(ids_in(&moved, "doing"), vec!["x", "a"]);
    }

    #[test]
    fn should_see_a_drop_in_place_in_its_own_row_as_no_move() {
        let (_, tasks) = board();
        let own_module = row_target("todo", Some("b"), RowKey::Module(None));
        let own_priority = row_target("todo", Some("b"), RowKey::Priority(Priority::None));

        assert!(is_noop(&tasks, "b", &own_module));
        assert!(is_noop(&tasks, "b", &own_priority));
        assert!(!is_noop(&tasks, "b", &row_target("todo", Some("b"), RowKey::Module(Some("m1".into())))));
        assert!(!is_noop(&tasks, "b", &row_target("todo", Some("b"), RowKey::Priority(Priority::High))));
    }

    #[test]
    fn should_not_change_a_row_without_one_or_for_an_unknown_card() {
        let (_, tasks) = board();

        assert!(!changes_row(&tasks, "a", &target("todo", None)));
        assert!(!changes_row(&tasks, "missing", &row_target("todo", None, RowKey::Module(Some("m".into())))));
    }

    #[test]
    fn should_patch_only_the_rows_field_on_the_server() {
        let (_, tasks) = board();
        let loaded = find(&tasks, "a");

        let (method, args) = RowKey::Module(Some("m2".into())).server_call(loaded);

        assert_eq!(method, "update_task_from");
        assert_eq!(args["task"]["module_id"], json!("m2"));
        let mut expected = args["base"].clone();
        expected["module_id"] = json!("m2");
        assert_eq!(args["task"], expected);
        assert_eq!(RowKey::Module(None).server_call(loaded).1["task"]["module_id"], Value::Null);
        assert_eq!(RowKey::Priority(Priority::High).server_call(loaded).1["task"]["priority"], json!("high"));
        assert_eq!(
            RowKey::Assignee("Sam".into()).server_call(loaded),
            ("set_task_assignee", json!({ "id": "a", "assignee": "Sam" }))
        );
    }

    #[test]
    fn should_key_rows_of_different_kinds_apart() {
        let keys = [
            RowKey::Assignee(String::new()).key(),
            RowKey::Module(None).key(),
            RowKey::Module(Some("urgent".into())).key(),
            RowKey::Priority(Priority::Urgent).key(),
        ];

        for (index, key) in keys.iter().enumerate() {
            assert!(!keys[index + 1..].contains(key), "{key}");
        }
    }

    #[test]
    fn should_list_the_projects_people_then_others_then_unassigned() {
        let tasks = [
            task_with("a", 1, json!({ "assignee": "zoe" })),
            task_with("b", 2, json!({ "assignee": "Lee" })),
            task_with("c", 3, json!({ "assignee": "Ana" })),
            task_with("d", 4, json!({ "assignee": "" })),
            task_with("e", 5, json!({ "assignee": "Ana" })),
        ];

        let rows = assignee_rows(&tasks, &["Lee".into(), "Sam".into()]);

        assert_eq!(rows, ["Lee", "Sam", "Ana", "zoe", ""]);
    }

    #[test]
    fn should_see_a_drop_in_place_as_no_move() {
        let (_, tasks) = board();

        assert!(is_noop(&tasks, "b", &target("todo", Some("b"))));
        assert!(is_noop(&tasks, "b", &target("todo", Some("c"))));
        assert!(is_noop(&tasks, "c", &target("todo", None)));
        assert!(!is_noop(&tasks, "b", &target("todo", Some("a"))));
        assert!(!is_noop(&tasks, "a", &target("todo", None)));
        assert!(!is_noop(&tasks, "a", &target("doing", None)));
    }

    #[test]
    fn should_move_a_card_to_another_lane_before_a_card() {
        let (lanes, tasks) = board();

        let moved = apply_move(&tasks, &lanes, "b", &target("doing", Some("x"))).unwrap();

        assert_eq!(ids_in(&moved, "todo"), vec!["a", "c"]);
        assert_eq!(ids_in(&moved, "doing"), vec!["b", "x"]);
        let b = moved.iter().find(|task| task.data.id == "b").unwrap();
        assert_eq!(b.data.status, Status::Doing);
        assert_eq!(moved.len(), 4);
    }

    #[test]
    fn should_reorder_a_card_within_its_lane() {
        let (lanes, tasks) = board();

        let moved = apply_move(&tasks, &lanes, "c", &target("todo", Some("a"))).unwrap();

        assert_eq!(ids_in(&moved, "todo"), vec!["c", "a", "b"]);
        let orders: Vec<i64> = lane_tasks(&moved, "todo").iter().map(|task| task.data.sort_order).collect();
        assert_eq!(orders, vec![1, 2, 3]);
    }

    #[test]
    fn should_move_a_card_to_the_end_of_a_lane() {
        let (lanes, tasks) = board();

        let moved = apply_move(&tasks, &lanes, "a", &target("doing", None)).unwrap();

        assert_eq!(ids_in(&moved, "doing"), vec!["x", "a"]);
    }

    #[test]
    fn should_keep_a_sorted_drop_in_place_or_send_it_to_the_end() {
        let (_, tasks) = board();

        let own = stored_target(&tasks, "b", &target("todo", Some("a")));
        assert_eq!(own, target("todo", Some("b")));
        assert!(is_noop(&tasks, "b", &own));
        assert_eq!(stored_target(&tasks, "b", &target("doing", Some("x"))), target("doing", None));
        assert_eq!(stored_target(&tasks, "missing", &target("todo", Some("a"))), target("todo", None));
    }

    #[test]
    fn should_not_move_what_is_not_loaded() {
        let (lanes, tasks) = board();

        assert_eq!(apply_move(&tasks, &lanes, "missing", &target("doing", None)), None);
        assert_eq!(apply_move(&tasks, &lanes, "a", &target("missing", None)), None);
    }
}
