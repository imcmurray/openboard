//! 🗂️ Laying tasks out on the board.

use crate::model::{Lane, Status, Task};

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

/// The index `move_task` takes to put `dragged` in `lane_tasks` just before `before`, or at the end
/// when `before` is `None` or not in the lane. The store counts positions with the dragged task left
/// out, so it is left out here too.
pub fn drop_index(lane_tasks: &[Task], dragged: &str, before: Option<&str>) -> u32 {
    let others: Vec<&Task> = lane_tasks.iter().filter(|task| task.data.id != dragged).collect();
    let index = before.and_then(|before| others.iter().position(|task| task.data.id == before)).unwrap_or(others.len());
    u32::try_from(index).expect("A lane holds fewer than 4 billion tasks.")
}

/// Tasks whose title or id contains every word of `filter`, ignoring case.
pub fn matches(task: &Task, project_key: &str, filter: &str) -> bool {
    let haystack = format!("{} {}", task.display_id(project_key), task.data.title).to_lowercase();
    filter.split_whitespace().all(|word| haystack.contains(&word.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::task;

    fn lane(id: &str, status: Status, sort_order: i64) -> Lane {
        Lane { id: id.into(), name: id.into(), status, sort_order }
    }

    fn ids(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(|task| task.data.id.as_str()).collect()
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
    fn should_drop_at_the_end_of_a_lane() {
        let lane = [task("a", "l", 1, 0)];

        assert_eq!(drop_index(&lane, "x", None), 1);
        assert_eq!(drop_index(&lane, "x", Some("missing")), 1);
        assert_eq!(drop_index(&[], "x", None), 0);
    }

    #[test]
    fn should_match_every_word_in_title_or_id() {
        let task = task("t", "l", 12, 0);

        assert!(matches(&task, "HELP", ""));
        assert!(matches(&task, "HELP", "help-12"));
        assert!(matches(&task, "HELP", "task 12"));
        assert!(!matches(&task, "HELP", "task printer"));
    }
}
