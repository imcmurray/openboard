//! ⌘ The Ctrl K palette's commands: which fit this role and context, and which match what is typed.

use crate::address::Tab;
use crate::appearance::{Appearance, Scheme, Surface};
use crate::filters::priority_name;
use crate::model::{Lane, Priority, Status};
use crate::sort::Sort;

/// Which way along the lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Next,
    Previous,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRef {
    pub id: String,
    pub name: String,
    pub key: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowAs {
    Board,
    List,
}

/// The work item open in the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenItem {
    pub task_id: String,
    pub project_id: String,
    /// "OB-12".
    pub shown_id: String,
    pub lane_id: String,
    pub status: Status,
    pub priority: Priority,
    /// "" for nobody.
    pub assignee: String,
    pub pinned: bool,
    /// That project's lanes in board order.
    pub lanes: Vec<Lane>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub admin: bool,
    /// Some when the page is a project page (any tab); its project.
    pub project_page: Option<ProjectRef>,
    /// The id of the project the sidebar shows, if any.
    pub current_project_id: Option<String>,
    pub projects: Vec<ProjectRef>,
    pub team: Vec<String>,
    pub appearance: Appearance,
    pub item: Option<OpenItem>,
    /// Whether the sidebar is hidden (picks "Hide Sidebar" or "Show Sidebar").
    pub sidebar_hidden: bool,
    /// The sort in use; None when this view has no Sort.
    pub sort: Option<Sort>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    NewWorkItem,
    NewProject,
    MyWork,
    Team,
    Organization,
    AllProjects,
    /// A project id.
    SwitchTo(String),
    Surface(Surface),
    Scheme(Scheme),
    OpenTab(Tab),
    ShowAs(ShowAs),
    ProjectSettings(String),
    EditTheme(String),
    RenameProject,
    NewModule,
    Export(String),
    MarkDone {
        task_id: String,
        lane_id: String,
    },
    MoveTo {
        task_id: String,
        lane_id: String,
    },
    SetPriority {
        task_id: String,
        priority: Priority,
    },
    Assign {
        task_id: String,
        name: String,
    },
    Unassign(String),
    MoveToProject {
        task_id: String,
        project_id: String,
    },
    /// New Work Item in `project_id`, linked to `task_id`.
    CreateLinked {
        task_id: String,
        project_id: String,
    },
    /// The shown id.
    CopyId(String),
    Archive(String),
    Pin(String),
    Unpin(String),
    Delete(String),
    Home,
    /// Task id.
    Rename(String),
    ToggleSidebar,
    Shortcuts,
    Sort(Sort),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub title: String,
    pub keywords: String,
    pub shortcut: Option<&'static str>,
    pub action: Action,
}

/// Most commands listed for a non-empty query.
pub const MAX_MATCHES: usize = 8;

fn command(title: impl Into<String>, keywords: impl Into<String>, action: Action) -> Command {
    Command { title: title.into(), keywords: keywords.into(), shortcut: None, action }
}

/// A command that also has a keyboard shortcut.
fn keyed(shortcut: &'static str, title: impl Into<String>, keywords: impl Into<String>, action: Action) -> Command {
    Command { shortcut: Some(shortcut), ..command(title, keywords, action) }
}

/// The lane after/before `item.lane_id` in `item.lanes` (already in board order); None at the ends,
/// when the lane isn't in the list, or when the list is empty.
pub fn next_lane(item: &OpenItem, step: Step) -> Option<String> {
    let at = item.lanes.iter().position(|lane| lane.id == item.lane_id)?;
    let to = match step {
        Step::Next => at + 1,
        Step::Previous => at.checked_sub(1)?,
    };
    item.lanes.get(to).map(|lane| lane.id.clone())
}

/// The first Done lane in `item.lanes`, unless the item is already Done.
pub fn done_lane(item: &OpenItem) -> Option<String> {
    let done = item.lanes.iter().find(|lane| lane.status == Status::Done);
    done.filter(|_| item.status != Status::Done).map(|lane| lane.id.clone())
}

/// Every command that fits this role and context.
pub fn available(context: &Context) -> Vec<Command> {
    let mut commands = Vec::new();
    if !context.projects.is_empty() {
        commands.push(keyed("N", "New Work Item…", "create add task issue", Action::NewWorkItem));
    }
    if context.admin {
        commands.push(command("New Project…", "create add space", Action::NewProject));
    }
    commands.push(keyed("G H", "Go to Home", "start dashboard greeting", Action::Home));
    commands.push(keyed("G M", "Go to My work", "home mine", Action::MyWork));
    commands.push(keyed("G T", "Go to Team", "people", Action::Team));
    if context.admin {
        commands.push(command("Go to Organization", "people projects leads members who owns", Action::Organization));
    }
    commands.push(keyed("P", "All Projects…", "list switch go projects", Action::AllProjects));
    if let Some(project) = &context.project_page {
        project_commands(project, context.admin, &mut commands);
    }
    let showing = context.project_page.as_ref().map(|project| &project.id);
    for project in context.projects.iter().filter(|project| Some(&project.id) != showing) {
        let keywords = format!("{} project space", project.key);
        commands.push(command(format!("Switch to {}", project.name), keywords, Action::SwitchTo(project.id.clone())));
    }
    if let Some(item) = &context.item {
        item_commands(item, &context.team, &context.projects, context.admin, &mut commands);
    }
    if let (Some(_), Some(active)) = (&context.project_page, context.sort) {
        for sort in Sort::ALL.into_iter().filter(|sort| *sort != active) {
            let title = format!("Sort: {}", sort.title());
            commands.push(command(title, "order arrange cards", Action::Sort(sort)));
        }
    }
    for surface in Surface::ALL.into_iter().filter(|surface| *surface != context.appearance.surface) {
        let title = format!("Use {}", surface.title());
        commands.push(command(title, "appearance surface", Action::Surface(surface)));
    }
    for scheme in Scheme::ALL.into_iter().filter(|scheme| *scheme != context.appearance.scheme) {
        let title = format!("Theme: {}", scheme.title());
        commands.push(command(title, "appearance scheme mode", Action::Scheme(scheme)));
    }
    let sidebar = if context.sidebar_hidden { "Show Sidebar" } else { "Hide Sidebar" };
    commands.push(keyed("\\", sidebar, "toggle navigation panel", Action::ToggleSidebar));
    commands.push(keyed("?", "Keyboard Shortcuts", "keys help hotkeys", Action::Shortcuts));
    commands
}

/// The commands of a project's page. Each also matches on the project's name.
fn project_commands(project: &ProjectRef, admin: bool, commands: &mut Vec<Command>) {
    let name = &project.name;
    for tab in Tab::SHOWN {
        let go = command(format!("Go to {}", tab.title()), format!(" {name}"), Action::OpenTab(tab));
        let shortcut = match tab {
            Tab::Overview => Some("1"),
            Tab::Board => Some("2"),
            Tab::Modules => Some("3"),
            Tab::Labels => Some("4"),
            Tab::Archived => None,
        };
        commands.push(Command { shortcut, ..go });
    }
    let archived = format!("Archived Items in {name}");
    commands.push(keyed("G A", archived, format!("restore archive {name}"), Action::OpenTab(Tab::Archived)));
    let mut add = |title: String, keywords: &str, action: Action| {
        commands.push(command(title, format!("{keywords} {name}"), action));
    };
    add("Show as Board".to_string(), "view layout", Action::ShowAs(ShowAs::Board));
    add("Show as List".to_string(), "view layout", Action::ShowAs(ShowAs::List));
    if admin {
        let id = || project.id.clone();
        add(format!("Project Settings for {name}…"), "key labels", Action::ProjectSettings(id()));
        add(format!("Edit Theme of {name}…"), "color colour gradient grain", Action::EditTheme(id()));
        add(format!("Rename {name}"), "project", Action::RenameProject);
        add(format!("New Module in {name}…"), "create", Action::NewModule);
    }
    // Members export too, as from the Project options menu.
    add(format!("Export {name}"), "download json backup", Action::Export(project.id.clone()));
}

/// The commands on the work item open in the panel.
fn item_commands(item: &OpenItem, team: &[String], projects: &[ProjectRef], admin: bool, commands: &mut Vec<Command>) {
    let id = &item.shown_id;
    let task_id = || item.task_id.clone();
    if let Some(lane_id) = done_lane(item) {
        let action = Action::MarkDone { task_id: task_id(), lane_id };
        commands.push(keyed("Ctrl+Enter", format!("Mark {id} as Done"), "complete finish close", action));
    }
    let steps = [(Step::Next, "]", "Next", "forward"), (Step::Previous, "[", "Previous", "back")];
    for (step, shortcut, word, keyword) in steps {
        if let Some(lane_id) = next_lane(item, step) {
            let action = Action::MoveTo { task_id: task_id(), lane_id };
            let title = format!("Move {id} to {word} Lane");
            commands.push(keyed(shortcut, title, format!("status lane {keyword}"), action));
        }
    }
    for lane in item.lanes.iter().filter(|lane| lane.id != item.lane_id) {
        let action = Action::MoveTo { task_id: task_id(), lane_id: lane.id.clone() };
        commands.push(command(format!("Move {id} to {}", lane.name), "status lane", action));
    }
    for priority in Priority::ALL.into_iter().filter(|priority| *priority != item.priority) {
        let title = format!("Set {id} Priority to {}", priority_name(priority));
        commands.push(command(title, "importance", Action::SetPriority { task_id: task_id(), priority }));
    }
    for name in team.iter().filter(|name| **name != item.assignee) {
        let action = Action::Assign { task_id: task_id(), name: name.clone() };
        commands.push(command(format!("Assign {id} to {name}"), "assignee owner", action));
    }
    if !item.assignee.is_empty() {
        commands.push(command(format!("Unassign {id}"), "assignee nobody", Action::Unassign(task_id())));
    }
    commands.push(keyed("R", format!("Rename {id}"), "title edit", Action::Rename(task_id())));
    commands.push(command(format!("Copy {id}"), "id clipboard", Action::CopyId(id.clone())));
    commands.push(command(format!("Archive {id}"), "hide remove task", Action::Archive(task_id())));
    for project in projects {
        let action = Action::CreateLinked { task_id: task_id(), project_id: project.id.clone() };
        let title = format!("New Item in {} Linked to {id}…", project.name);
        commands.push(command(title, format!("{} create follow up hand off handoff", project.key), action));
    }
    if admin {
        let (word, action) =
            if item.pinned { ("Unpin", Action::Unpin(task_id())) } else { ("Pin", Action::Pin(task_id())) };
        commands.push(command(format!("{word} {id}"), "sidebar", action));
        commands.push(command(format!("Delete {id}…"), "remove task", Action::Delete(task_id())));
        for project in projects.iter().filter(|project| project.id != item.project_id) {
            let action = Action::MoveToProject { task_id: task_id(), project_id: project.id.clone() };
            let title = format!("Move {id} to Project {}", project.name);
            commands.push(command(title, format!("{} transfer space", project.key), action));
        }
    }
}

/// The words of `text`, lowercased: runs of letters and digits.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|character: char| !character.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase)
}

/// Every query word is the start of some word of the title or keywords. An empty query matches.
pub fn matches(command: &Command, query: &str) -> bool {
    let own: Vec<String> = words(&format!("{} {}", command.title, command.keywords)).collect();
    words(query).all(|wanted| own.iter().any(|word| word.starts_with(&wanted)))
}

/// Blank query: all of `commands`. Otherwise the ones that match, in order, at most [`MAX_MATCHES`].
pub fn matching(commands: Vec<Command>, query: &str) -> Vec<Command> {
    if query.trim().is_empty() {
        return commands;
    }
    commands.into_iter().filter(|command| matches(command, query)).take(MAX_MATCHES).collect()
}
