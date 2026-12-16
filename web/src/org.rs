//! 🧭 Who is on each project: its lead and its members, for organizing only. Nobody sees more or
//! less for it. The Organization page's grid, the assignee New Work Item starts with, and the order
//! Home lists projects in.

use crate::model::{ProjectPerson, ProjectRole, Teammate};

/// What one person is on one project: a cell of the Organization grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Off,
    Member,
    Lead,
}

impl Place {
    /// What a click on the cell makes it: not on it → member → lead → not on it.
    pub fn next(self) -> Place {
        match self {
            Place::Off => Place::Member,
            Place::Member => Place::Lead,
            Place::Lead => Place::Off,
        }
    }

    /// "Lead", "Member", "Not on it".
    pub fn title(self) -> &'static str {
        match self {
            Place::Off => "Not on it",
            Place::Member => "Member",
            Place::Lead => "Lead",
        }
    }

    pub fn css_class(self) -> &'static str {
        match self {
            Place::Off => "off",
            Place::Member => "member",
            Place::Lead => "lead",
        }
    }
}

/// What `name` is on `project_id`.
pub fn place(people: &[ProjectPerson], project_id: &str, name: &str) -> Place {
    match people.iter().find(|person| person.project_id == project_id && person.name == name) {
        Some(person) if person.role == ProjectRole::Lead => Place::Lead,
        Some(_) => Place::Member,
        None => Place::Off,
    }
}

/// The people on `project_id` who are on the team, the lead first, then the members in order.
pub fn on_project<'a>(people: &'a [ProjectPerson], project_id: &str, team: &[Teammate]) -> Vec<&'a ProjectPerson> {
    let mut found: Vec<&ProjectPerson> = people
        .iter()
        .filter(|person| person.project_id == project_id && team.iter().any(|teammate| teammate.name == person.name))
        .collect();
    // Stable: members keep the store's order.
    found.sort_by_key(|person| person.role != ProjectRole::Lead);
    found
}

/// The project's lead, when they are on the team.
pub fn lead(people: &[ProjectPerson], project_id: &str, team: &[Teammate]) -> Option<String> {
    on_project(people, project_id, team)
        .into_iter()
        .find(|person| person.role == ProjectRole::Lead)
        .map(|person| person.name.clone())
}

/// The ids of the projects `name` leads, in `project_ids` order.
pub fn led_by(people: &[ProjectPerson], project_ids: &[String], name: &str) -> Vec<String> {
    project_ids.iter().filter(|id| place(people, id, name) == Place::Lead).cloned().collect()
}

/// The arguments `set_project_people` takes after `name` becomes `wanted` on `project_id`: a new lead
/// makes the old one a member; a new member goes last; everyone else keeps their place. People off
/// the team are kept as they are, so the grid never drops what it doesn't show.
pub fn with_place(people: &[ProjectPerson], project_id: &str, name: &str, wanted: Place) -> (String, Vec<String>) {
    let mine: Vec<&ProjectPerson> = people.iter().filter(|person| person.project_id == project_id).collect();
    let old_lead = mine.iter().find(|person| person.role == ProjectRole::Lead).map(|person| person.name.clone());
    let mut members: Vec<String> = mine
        .iter()
        .filter(|person| person.role == ProjectRole::Member && person.name != name)
        .map(|person| person.name.clone())
        .collect();
    let lead = match wanted {
        Place::Lead => {
            if let Some(old) = old_lead.filter(|old| old != name) {
                members.insert(0, old);
            }
            name.to_string()
        }
        Place::Member | Place::Off => {
            if wanted == Place::Member {
                let at = mine.iter().filter(|person| person.role == ProjectRole::Member).position(|p| p.name == name);
                members.insert(at.unwrap_or(members.len()).min(members.len()), name.to_string());
            }
            old_lead.filter(|old| old != name).unwrap_or_default()
        }
    };
    (lead, members)
}

/// `project_ids` with the ones `name` leads first, then the ones they're a member of, then the rest;
/// each group keeps its order.
pub fn mine_first(project_ids: &[String], people: &[ProjectPerson], name: &str) -> Vec<String> {
    let mut ordered = project_ids.to_vec();
    ordered.sort_by_key(|id| match place(people, id, name) {
        Place::Lead => 0,
        Place::Member => 1,
        Place::Off => 2,
    });
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Role;

    fn person(project_id: &str, name: &str, role: ProjectRole) -> ProjectPerson {
        ProjectPerson { project_id: project_id.into(), name: name.into(), role }
    }

    fn team(names: &[&str]) -> Vec<Teammate> {
        names.iter().map(|name| Teammate { name: (*name).into(), role: Role::Member, level: None }).collect()
    }

    fn people() -> Vec<ProjectPerson> {
        vec![
            person("web", "Sam", ProjectRole::Lead),
            person("web", "Lee", ProjectRole::Member),
            person("web", "Ana", ProjectRole::Member),
            person("ops", "Lee", ProjectRole::Lead),
        ]
    }

    #[test]
    fn a_click_cycles_off_member_lead_off() {
        assert_eq!(Place::Off.next(), Place::Member);
        assert_eq!(Place::Member.next(), Place::Lead);
        assert_eq!(Place::Lead.next(), Place::Off);
    }

    #[test]
    fn reads_each_cell() {
        let people = people();
        assert_eq!(place(&people, "web", "Sam"), Place::Lead);
        assert_eq!(place(&people, "web", "Ana"), Place::Member);
        assert_eq!(place(&people, "ops", "Sam"), Place::Off);
    }

    #[test]
    fn a_new_lead_makes_the_old_one_the_first_member() {
        assert_eq!(with_place(&people(), "web", "Ana", Place::Lead), ("Ana".into(), vec!["Sam".into(), "Lee".into()]));
    }

    #[test]
    fn the_lead_stepping_down_stays_a_member_or_leaves() {
        assert_eq!(with_place(&people(), "web", "Sam", Place::Off), (String::new(), vec!["Lee".into(), "Ana".into()]));
        assert_eq!(
            with_place(&people(), "web", "Sam", Place::Member),
            (String::new(), vec!["Lee".into(), "Ana".into(), "Sam".into()])
        );
    }

    #[test]
    fn a_member_joins_last_and_leaves_without_moving_the_rest() {
        assert_eq!(
            with_place(&people(), "web", "Kim", Place::Member),
            ("Sam".into(), vec!["Lee".into(), "Ana".into(), "Kim".into()])
        );
        assert_eq!(with_place(&people(), "web", "Lee", Place::Off), ("Sam".into(), vec!["Ana".into()]));
        assert_eq!(with_place(&people(), "new", "Kim", Place::Lead), ("Kim".into(), vec![]));
    }

    #[test]
    fn shows_only_people_on_the_team_lead_first() {
        let mut people = people();
        people.insert(0, person("web", "Gone", ProjectRole::Member));
        let names: Vec<&str> =
            on_project(&people, "web", &team(&["Ana", "Lee", "Sam"])).iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Sam", "Lee", "Ana"]);
        assert_eq!(lead(&people, "web", &team(&["Lee"])), None);
        assert_eq!(lead(&people, "ops", &team(&["Lee"])), Some("Lee".into()));
    }

    #[test]
    fn puts_my_projects_first() {
        let ids = vec!["home".to_string(), "web".into(), "ops".into()];
        assert_eq!(mine_first(&ids, &people(), "Lee"), ["ops", "web", "home"]);
        assert_eq!(led_by(&people(), &ids, "Lee"), ["ops"]);
    }
}
