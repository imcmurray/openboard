//! 👥 Who is doing what: "My work" and the Team page.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::cues;
use crate::model::{Status, Task, Teammate};

/// Initials for an avatar: "Sam Lee" is "SL", "Ian" is "I".
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let first = |word: &str| word.chars().next().map(|letter| letter.to_uppercase().collect::<String>());
    match words.as_slice() {
        [] => String::new(),
        [only] => first(only).unwrap_or_default(),
        [head, .., tail] => format!("{}{}", first(head).unwrap_or_default(), first(tail).unwrap_or_default()),
    }
}

fn rank(status: Status) -> u8 {
    match status {
        Status::Doing => 0,
        Status::Todo => 1,
        Status::Backlog => 2,
        Status::Done => 3,
    }
}

/// Puts what's under way first, then what's next, the urgent before the rest, then by due date
/// (items without one last).
fn work_order(task: &Task) -> (u8, std::cmp::Reverse<crate::model::PriorityRank>, bool, String, i64) {
    let due = task.data.due_date.clone();
    (
        rank(task.data.status),
        std::cmp::Reverse(task.data.priority.rank()),
        due.is_none(),
        due.unwrap_or_default(),
        task.data.created_at,
    )
}

/// Open items assigned to `name`, across projects, in working order.
pub fn my_work(tasks: &[Task], name: &str) -> Vec<Task> {
    let mut mine: Vec<Task> =
        tasks.iter().filter(|task| task.data.assignee == name && task.data.status != Status::Done).cloned().collect();
    mine.sort_by_key(work_order);
    mine
}

#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub name: String,
    /// False for a name only found on tasks: someone since taken off the team.
    pub on_team: bool,
    pub doing: Vec<Task>,
    pub next: Vec<Task>,
    /// Finished in the period, newest first.
    pub done: Vec<Task>,
    /// Their items that are not Done and are overdue (`cues::is_overdue`), any status incl. Backlog.
    pub overdue: usize,
    /// Their In Progress items that are stale (`cues::stale_days` is Some).
    pub stale: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TeamSummary {
    pub people: Vec<Person>,
    /// Items in progress or to do that nobody has taken.
    pub unassigned: Vec<Task>,
    /// Items without an assignee finished in the period, newest first.
    pub unassigned_done: Vec<Task>,
}

fn done_in_period(task: &Task, done_since: i64) -> bool {
    task.data.status == Status::Done && task.data.completed_at.is_some_and(|at| at >= done_since)
}

/// Those of `tasks` in one of `statuses`, in working order.
fn in_status(tasks: &[&Task], statuses: &[Status]) -> Vec<Task> {
    let mut picked: Vec<Task> =
        tasks.iter().filter(|task| statuses.contains(&task.data.status)).map(|task| (*task).clone()).collect();
    picked.sort_by_key(work_order);
    picked
}

/// Those of `tasks` finished at `done_since` or later, newest first.
fn finished(tasks: &[&Task], done_since: i64) -> Vec<Task> {
    let mut picked: Vec<Task> =
        tasks.iter().filter(|task| done_in_period(task, done_since)).map(|task| (*task).clone()).collect();
    picked.sort_by_key(|task| std::cmp::Reverse(task.data.completed_at));
    picked
}

/// Each person's work: in progress, to do next, and done at `done_since` or later, with how many of
/// their items are overdue on `today` or stale by `activity` at `now` (times in milliseconds since
/// 1970). Team members come in team order, then anyone else with an open or finished item to show.
pub fn summary(
    team: &[Teammate],
    tasks: &[Task],
    now: i64,
    done_since: i64,
    today: &str,
    activity: &HashMap<String, i64>,
) -> TeamSummary {
    let mut by_assignee: BTreeMap<&str, Vec<&Task>> = BTreeMap::new();
    for task in tasks {
        by_assignee.entry(task.data.assignee.as_str()).or_default().push(task);
    }
    let listed: BTreeSet<&str> = team.iter().map(|teammate| teammate.name.as_str()).collect();
    let others = by_assignee
        .iter()
        .filter(|(name, theirs)| {
            !name.is_empty()
                && !listed.contains(*name)
                && theirs.iter().any(|task| task.data.status != Status::Done || done_in_period(task, done_since))
        })
        .map(|(name, _)| (*name, false));
    let people = team
        .iter()
        .map(|teammate| (teammate.name.as_str(), true))
        .chain(others)
        .map(|(name, on_team)| {
            let theirs = by_assignee.get(&name).map_or(&[][..], Vec::as_slice);
            Person {
                name: name.to_string(),
                on_team,
                doing: in_status(theirs, &[Status::Doing]),
                next: in_status(theirs, &[Status::Todo]),
                done: finished(theirs, done_since),
                overdue: theirs.iter().filter(|task| cues::is_overdue(task, today)).count(),
                stale: theirs.iter().filter(|task| cues::stale_days(task, activity, now).is_some()).count(),
            }
        })
        .collect();
    let nobodys = by_assignee.get("").map_or(&[][..], Vec::as_slice);
    TeamSummary {
        people,
        unassigned: in_status(nobodys, &[Status::Doing, Status::Todo]),
        unassigned_done: finished(nobodys, done_since),
    }
}

/// The assignee to set when `task` is dropped on `target`'s card on the Team page (an empty
/// `target` is Unassigned), or `None` when the drop would change nothing or name someone who is not
/// on the team (the server refuses those).
pub fn reassign(task: &Task, target: &str, team: &[Teammate]) -> Option<String> {
    let on_team = target.is_empty() || team.iter().any(|teammate| teammate.name == target);
    (on_team && task.data.assignee != target).then(|| target.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Role;
    use crate::model::tests::task_with;
    use serde_json::json;

    const NOW: i64 = 1_797_105_339_621;
    const TODAY: &str = "2026-12-12";
    const DAY: i64 = 24 * 60 * 60 * 1000;

    fn summed(team: &[Teammate], tasks: &[Task]) -> TeamSummary {
        summary(team, tasks, NOW, NOW - 7 * DAY, TODAY, &HashMap::new())
    }

    fn ids(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(|task| task.data.id.as_str()).collect()
    }

    fn teammate(name: &str) -> Teammate {
        Teammate { name: name.into(), role: Role::Member, level: None }
    }

    #[test]
    fn should_make_initials_from_first_and_last_words() {
        assert_eq!(initials("Sam Lee"), "SL");
        assert_eq!(initials("Mary Jo van Dyke"), "MD");
        assert_eq!(initials("ian"), "I");
        assert_eq!(initials("  "), "");
        assert_eq!(initials("Élodie Ünal"), "ÉÜ");
    }

    #[test]
    fn should_list_my_open_items_under_way_first() {
        let tasks = [
            task_with("done", 1, json!({ "status": "done", "assignee": "Sam" })),
            task_with("todo", 2, json!({ "status": "todo", "assignee": "Sam" })),
            task_with("doing", 3, json!({ "status": "doing", "assignee": "Sam" })),
            task_with("backlog", 4, json!({ "status": "backlog", "assignee": "Sam" })),
            task_with("theirs", 5, json!({ "status": "doing", "assignee": "Ian" })),
        ];

        assert_eq!(ids(&my_work(&tasks, "Sam")), vec!["doing", "todo", "backlog"]);
    }

    #[test]
    fn should_put_urgent_then_soonest_due_first_within_a_status() {
        let tasks = [
            task_with("later", 1, json!({ "assignee": "Sam", "due_date": "2026-12-30" })),
            task_with("undated", 2, json!({ "assignee": "Sam" })),
            task_with("urgent", 3, json!({ "assignee": "Sam", "priority": "urgent" })),
            task_with("sooner", 4, json!({ "assignee": "Sam", "due_date": "2026-12-14" })),
        ];

        assert_eq!(ids(&my_work(&tasks, "Sam")), vec!["urgent", "sooner", "later", "undated"]);
    }

    #[test]
    fn should_sum_up_each_person_in_team_order() {
        let team = [teammate("Ian"), teammate("Sam")];
        let tasks = [
            task_with("a", 1, json!({ "status": "doing", "assignee": "Sam" })),
            task_with("b", 2, json!({ "status": "todo", "assignee": "Sam" })),
            task_with("c", 3, json!({ "status": "done", "assignee": "Sam", "completed_at": NOW - DAY })),
            task_with("d", 4, json!({ "status": "backlog", "assignee": "Sam" })),
        ];

        let summary = summed(&team, &tasks);

        assert_eq!(summary.people.iter().map(|person| person.name.as_str()).collect::<Vec<_>>(), vec!["Ian", "Sam"]);
        let sam = &summary.people[1];
        assert_eq!((ids(&sam.doing), ids(&sam.next), ids(&sam.done)), (vec!["a"], vec!["b"], vec!["c"]));
        assert_eq!(summary.people[0].doing, vec![]);
    }

    #[test]
    fn should_count_only_items_done_in_the_last_week_newest_first() {
        let team = [teammate("Sam")];
        let tasks = [
            task_with("old", 1, json!({ "status": "done", "assignee": "Sam", "completed_at": NOW - 8 * DAY })),
            task_with("edge", 2, json!({ "status": "done", "assignee": "Sam", "completed_at": NOW - 7 * DAY })),
            task_with("new", 3, json!({ "status": "done", "assignee": "Sam", "completed_at": NOW - 60_000 })),
            task_with("unstamped", 4, json!({ "status": "done", "assignee": "Sam", "completed_at": null })),
        ];

        assert_eq!(ids(&summed(&team, &tasks).people[0].done), vec!["new", "edge"]);
    }

    #[test]
    fn should_keep_finished_unassigned_items_apart_and_drop_people_with_only_old_ones() {
        let tasks = [
            task_with("nobodys", 1, json!({ "status": "done", "completed_at": NOW })),
            task_with("old", 2, json!({ "status": "done", "assignee": "Gone", "completed_at": NOW - 8 * DAY })),
        ];

        let summary = summed(&[], &tasks);

        assert_eq!(summary.people, vec![]);
        assert_eq!((ids(&summary.unassigned), ids(&summary.unassigned_done)), (vec![], vec!["nobodys"]));
    }

    #[test]
    fn should_list_open_unassigned_items_but_not_the_backlog() {
        let tasks = [
            task_with("doing", 1, json!({ "status": "doing" })),
            task_with("todo", 2, json!({ "status": "todo" })),
            task_with("backlog", 3, json!({ "status": "backlog" })),
            task_with("done", 4, json!({ "status": "done", "completed_at": NOW })),
        ];

        assert_eq!(ids(&summed(&[], &tasks).unassigned), vec!["doing", "todo"]);
    }

    #[test]
    fn should_keep_people_named_on_tasks_who_left_the_team() {
        let team = [teammate("Sam")];
        let tasks = [task_with("a", 1, json!({ "status": "doing", "assignee": "Former Colleague" }))];

        let summary = summed(&team, &tasks);

        assert_eq!(summary.people.len(), 2);
        assert_eq!((summary.people[1].name.as_str(), summary.people[1].on_team), ("Former Colleague", false));
        assert_eq!(ids(&summary.people[1].doing), vec!["a"]);
    }

    #[test]
    fn should_count_each_persons_overdue_items_in_any_open_status() {
        let team = [teammate("Ian"), teammate("Sam")];
        let past = "2026-12-01";
        let tasks = [
            task_with("a", 1, json!({ "status": "backlog", "assignee": "Sam", "due_date": past })),
            task_with("b", 2, json!({ "status": "todo", "assignee": "Sam", "due_date": past })),
            task_with("c", 3, json!({ "status": "doing", "assignee": "Sam", "due_date": past })),
            task_with("d", 4, json!({ "status": "done", "assignee": "Sam", "due_date": past })),
            task_with("e", 5, json!({ "status": "todo", "assignee": "Sam", "due_date": TODAY })),
            task_with("f", 6, json!({ "status": "todo", "assignee": "Ian", "due_date": past })),
            task_with("g", 7, json!({ "status": "todo", "due_date": past })),
        ];

        let summary = summed(&team, &tasks);

        assert_eq!(summary.people.iter().map(|person| person.overdue).collect::<Vec<_>>(), vec![1, 3]);
    }

    #[test]
    fn should_count_each_persons_stale_items_under_way() {
        let team = [teammate("Ian"), teammate("Sam")];
        let tasks = [
            task_with("old", 1, json!({ "status": "doing", "assignee": "Sam" })),
            task_with("fresh", 2, json!({ "status": "doing", "assignee": "Sam" })),
            task_with("waiting", 3, json!({ "status": "todo", "assignee": "Sam" })),
            task_with("nobodys", 4, json!({ "status": "doing" })),
        ];
        let activity: HashMap<String, i64> = [("old", 6), ("fresh", 1), ("waiting", 6), ("nobodys", 6)]
            .into_iter()
            .map(|(id, days)| (id.to_string(), NOW - days * DAY))
            .collect();

        let summary = summary(&team, &tasks, NOW, NOW - 7 * DAY, TODAY, &activity);

        assert_eq!(summary.people.iter().map(|person| person.stale).collect::<Vec<_>>(), vec![0, 1]);
    }

    #[test]
    fn should_reassign_a_dropped_item_to_a_teammate_or_nobody() {
        let team = [teammate("Ian"), teammate("Sam Lee")];
        let ians = task_with("t1", 1, json!({ "assignee": "Ian" }));
        let nobodys = task_with("t2", 2, json!({ "assignee": "" }));

        assert_eq!(reassign(&ians, "Sam Lee", &team).as_deref(), Some("Sam Lee"));
        assert_eq!(reassign(&ians, "", &team).as_deref(), Some(""));
        assert_eq!(reassign(&nobodys, "Ian", &team).as_deref(), Some("Ian"));
    }

    #[test]
    fn should_ignore_a_drop_that_changes_nothing_or_names_someone_off_the_team() {
        let team = [teammate("Ian")];
        let ians = task_with("t1", 1, json!({ "assignee": "Ian" }));
        let nobodys = task_with("t2", 2, json!({ "assignee": "" }));

        assert_eq!(reassign(&ians, "Ian", &team), None);
        assert_eq!(reassign(&nobodys, "", &team), None);
        assert_eq!(reassign(&ians, "Former Member", &team), None);
    }
}
