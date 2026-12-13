//! ⌘ The Ctrl K palette's commands: which fit this role and context, and which match what is typed.

use crate::address::Tab;
use crate::appearance::{Appearance, Scheme, Surface};
use crate::filters::priority_name;
use crate::model::{Lane, Priority, Status};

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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    NewWorkItem,
    NewProject,
    MyWork,
    Team,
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
    /// The shown id.
    CopyId(String),
    Archive(String),
    Pin(String),
    Unpin(String),
    Delete(String),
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

/// Every command that fits this role and context.
pub fn available(context: &Context) -> Vec<Command> {
    let mut commands = Vec::new();
    if !context.projects.is_empty() {
        let new_item = command("New Work Item…", "create add task issue", Action::NewWorkItem);
        commands.push(Command { shortcut: Some("N"), ..new_item });
    }
    if context.admin {
        commands.push(command("New Project…", "create add space", Action::NewProject));
    }
    commands.push(command("Go to My work", "home mine", Action::MyWork));
    commands.push(command("Go to Team", "people", Action::Team));
    commands.push(command("All Projects…", "list switch go projects", Action::AllProjects));
    if let Some(project) = &context.project_page {
        project_commands(project, context.admin, &mut commands);
    }
    let showing = context.project_page.as_ref().map(|project| &project.id);
    for project in context.projects.iter().filter(|project| Some(&project.id) != showing) {
        let keywords = format!("{} project space", project.key);
        commands.push(command(format!("Switch to {}", project.name), keywords, Action::SwitchTo(project.id.clone())));
    }
    if let Some(item) = &context.item {
        item_commands(item, &context.team, context.admin, &mut commands);
    }
    for surface in Surface::ALL.into_iter().filter(|surface| *surface != context.appearance.surface) {
        let title = format!("Use {}", surface.title());
        commands.push(command(title, "appearance surface", Action::Surface(surface)));
    }
    for scheme in Scheme::ALL.into_iter().filter(|scheme| *scheme != context.appearance.scheme) {
        let title = format!("Theme: {}", scheme.title());
        commands.push(command(title, "appearance scheme mode", Action::Scheme(scheme)));
    }
    commands
}

/// The commands of a project's page. Each also matches on the project's name.
fn project_commands(project: &ProjectRef, admin: bool, commands: &mut Vec<Command>) {
    let name = &project.name;
    let mut add = |title: String, keywords: &str, action: Action| {
        commands.push(command(title, format!("{keywords} {name}"), action));
    };
    for tab in Tab::SHOWN {
        add(format!("Go to {}", tab.title()), "", Action::OpenTab(tab));
    }
    add(format!("Archived Items in {name}"), "restore archive", Action::OpenTab(Tab::Archived));
    add("Show as Board".to_string(), "view layout", Action::ShowAs(ShowAs::Board));
    add("Show as List".to_string(), "view layout", Action::ShowAs(ShowAs::List));
    if admin {
        let id = || project.id.clone();
        add(format!("Project Settings for {name}…"), "key labels", Action::ProjectSettings(id()));
        add(format!("Edit Theme of {name}…"), "color colour gradient grain", Action::EditTheme(id()));
        add(format!("Rename {name}"), "project", Action::RenameProject);
        add(format!("New Module in {name}…"), "create", Action::NewModule);
        add(format!("Export {name}"), "download json backup", Action::Export(id()));
    }
}

/// The commands on the work item open in the panel.
fn item_commands(item: &OpenItem, team: &[String], admin: bool, commands: &mut Vec<Command>) {
    let id = &item.shown_id;
    let task_id = || item.task_id.clone();
    let done = item.lanes.iter().find(|lane| lane.status == Status::Done);
    if let Some(lane) = done.filter(|_| item.status != Status::Done) {
        let action = Action::MarkDone { task_id: task_id(), lane_id: lane.id.clone() };
        commands.push(command(format!("Mark {id} as Done"), "complete finish close", action));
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
    commands.push(command(format!("Copy {id}"), "id clipboard", Action::CopyId(id.clone())));
    commands.push(command(format!("Archive {id}"), "hide remove task", Action::Archive(task_id())));
    if admin {
        let (word, action) =
            if item.pinned { ("Unpin", Action::Unpin(task_id())) } else { ("Pin", Action::Pin(task_id())) };
        commands.push(command(format!("{word} {id}"), "sidebar", action));
        commands.push(command(format!("Delete {id}…"), "remove task", Action::Delete(task_id())));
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
