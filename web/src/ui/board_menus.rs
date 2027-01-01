//! 🧰 The lane, card, project, and pin menus, and the dialogs.

use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

use super::keys::ShortcutsDialog;
use super::menu::{Entry, MenuMemory, PopupMenu};
use super::new_item::NewWorkItem;
use super::sidebar::export_project;
use super::{Dialog, MenuKind, OpenMenu, State, Tab};
use crate::api;
use crate::appearance::{Scheme, Surface};
use crate::board::{columns, delete_target, lane_move_index, other_lanes};
use crate::display::{Density, Display, DoneLanes, DoneWindow, Rows};
use crate::draft::Link;
use crate::filters::priority_name;
use crate::level::{Feature, Level};
use crate::menu::{Anchor, CardItem, LaneItem, card_items, lane_items};
use crate::model::{Edit, Kind, Label, Lane, Module, Priority, Project, Status, Task, Teammate};
use crate::sort::Sort;
use crate::spaces::{Scope, is_pinned};
use crate::theme::{PRESETS, ThemeDraft, ThemeMode};

/// What an open menu was drawn from; it is drawn again only when one of these changes.
#[derive(Clone, PartialEq)]
struct Shown {
    open: OpenMenu,
    lanes: Vec<Lane>,
    task: Option<Task>,
    labels: Vec<Label>,
    team: Vec<Teammate>,
    pinned: bool,
    project: String,
    modules: Vec<Module>,
}

/// Opens a menu, closing any other.
pub fn open_menu(state: State, kind: MenuKind, anchor: Anchor) {
    state.menu.set(Some(OpenMenu { kind, anchor }));
}

/// Closes the open menu. With `return_focus`, focus goes to what opened it, if that is still there.
pub fn close_menu(state: State, return_focus: bool) {
    let Some(open) = state.menu.get_untracked() else { return };
    state.menu.set(None);
    if !return_focus {
        return;
    }
    let selector = match &open.kind {
        MenuKind::Lane(id) => format!("[data-lane-options=\"{id}\"]"),
        MenuKind::Card(id) => format!("[data-task-id=\"{id}\"]"),
        MenuKind::Project(_) => "[data-project-options]".to_string(),
        MenuKind::Pin(id) => format!("[data-pin-id=\"{id}\"]"),
        MenuKind::Appearance => "[data-appearance-options]".to_string(),
        MenuKind::Filters => "[data-filters-options]".to_string(),
        MenuKind::Display => "[data-display-options]".to_string(),
        MenuKind::Sort => "[data-sort-options]".to_string(),
    };
    let opener = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector(&selector).ok().flatten())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(opener) = opener {
        let _ = opener.focus();
    }
}

fn find_task(state: State, task_id: &str) -> Option<Task> {
    state.tasks.with(|tasks| tasks.iter().find(|task| task.data.id == task_id).cloned())
}

fn lane_name(state: State, lane_id: &str) -> String {
    state
        .lanes
        .with(|lanes| lanes.iter().find(|lane| lane.id == lane_id).map(|lane| lane.name.clone()))
        .unwrap_or_default()
}

fn project_name(state: State, project_id: &str) -> String {
    state
        .projects
        .with(|projects| projects.iter().find(|project| project.id == project_id).map(|project| project.name.clone()))
        .unwrap_or_default()
}

fn display_id(state: State, task: &Task) -> String {
    task.display_id(&state.project_key(&task.data.project_id))
}

/// Draws the menu in `state.menu`, outside the board so a redraw there never removes it.
#[component]
pub fn MenuHost() -> impl IntoView {
    let state = expect_context::<State>();
    let memory = MenuMemory::new();
    provide_context(memory);

    // A menu goes away with its lane, task, project, or pin.
    Effect::new(move |_| {
        let gone = state.menu.with(|menu| {
            menu.as_ref().is_some_and(|open| match &open.kind {
                MenuKind::Lane(id) => !state.lanes.with(|lanes| lanes.iter().any(|lane| &lane.id == id)),
                MenuKind::Card(id) => find_task(state, id).is_none(),
                MenuKind::Project(id) => !state.projects.with(|projects| projects.iter().any(|it| &it.id == id)),
                MenuKind::Pin(id) => !state.pins.with(|pins| pins.iter().any(|pin| &pin.id == id)),
                MenuKind::Appearance | MenuKind::Filters | MenuKind::Display | MenuKind::Sort => false,
            })
        });
        if gone {
            state.menu.set(None);
        }
    });

    let shown = Memo::new(move |_| {
        let open = state.menu.get()?;
        let (task, labels, team) = match &open.kind {
            MenuKind::Card(id) => (Some(find_task(state, id)?), state.labels.get(), state.team.get()),
            MenuKind::Filters => (None, state.labels.get(), Vec::new()),
            _ => (None, Vec::new(), Vec::new()),
        };
        let modules = if open.kind == MenuKind::Filters { state.modules.get() } else { Vec::new() };
        let pinned = match &open.kind {
            MenuKind::Card(id) => state.pins.with(|pins| is_pinned(pins, id)),
            _ => false,
        };
        let project = match &open.kind {
            MenuKind::Project(id) => project_name(state, id),
            _ => String::new(),
        };
        // The header's menus don't list lanes, so a reload that brings them must not redraw these.
        let lanes = match &open.kind {
            MenuKind::Filters | MenuKind::Display | MenuKind::Sort => Vec::new(),
            _ => state.lanes.get(),
        };
        Some(Shown { open, lanes, task, labels, team, pinned, project, modules })
    });
    let generation = StoredValue::new(0_u64);
    let last = StoredValue::new(None::<OpenMenu>);
    let each = move || {
        let open = shown.get().map(|shown| shown.open);
        if last.with_value(|last| last != &open) {
            memory.reset();
            last.set_value(open.clone());
        }
        generation.update_value(|generation| *generation += 1);
        open.map(|open| (generation.get_value(), open))
    };

    view! {
        <For
            each=each
            key=|(generation, _)| *generation
            children=move |(_, open): (u64, OpenMenu)| {
                let (label, entries) = match &open.kind {
                    MenuKind::Lane(id) => (format!("Lane options for {}", lane_name(state, id)), lane_entries(state, id)),
                    MenuKind::Card(id) => (
                        find_task(state, id).map(|task| format!("Actions for {}", display_id(state, &task))).unwrap_or_default(),
                        card_entries(state, id),
                    ),
                    MenuKind::Project(id) => {
                        (format!("Project options for {}", project_name(state, id)), project_entries(state, id))
                    }
                    MenuKind::Pin(id) => ("Pinned item options".to_string(), pin_entries(state, id)),
                    MenuKind::Appearance => ("Appearance".to_string(), appearance_entries(state)),
                    MenuKind::Filters => ("Filters".to_string(), filters_entries(state)),
                    MenuKind::Display => ("Display".to_string(), display_entries(state)),
                    MenuKind::Sort => ("Sort".to_string(), sort_entries(state)),
                };
                view! {
                    <PopupMenu
                        label=label
                        anchor=open.anchor
                        entries=entries
                        on_close=Callback::new(move |return_focus| close_menu(state, return_focus))
                    />
                }
            }
        />
    }
}

fn action(label: &str, run: impl Fn() + Send + Sync + 'static) -> Entry {
    Entry::Action { label: label.to_string(), enabled: true, destructive: false, run: Callback::new(move |()| run()) }
}

fn destructive(label: &str, run: impl Fn() + Send + Sync + 'static) -> Entry {
    Entry::Action { label: label.to_string(), enabled: true, destructive: true, run: Callback::new(move |()| run()) }
}

/// A radio that runs `choose` only when it isn't the current choice.
fn radio(label: &str, checked: bool, icon: Option<Status>, choose: impl Fn() + Send + Sync + 'static) -> Entry {
    let run = Callback::new(move |()| {
        if !checked {
            choose();
        }
    });
    Entry::Radio { label: label.to_string(), checked, icon, run }
}

/// Glass or solid surfaces, and the page's light or dark.
fn appearance_entries(state: State) -> Vec<Entry> {
    let current = state.appearance.get_untracked();
    let mut entries = vec![Entry::Heading("Interface".to_string())];
    entries.extend(Surface::ALL.into_iter().map(|surface| {
        radio(surface.title(), surface == current.surface, None, move || {
            state.appearance.update(|appearance| appearance.surface = surface);
        })
    }));
    entries.push(Entry::Separator);
    entries.push(Entry::Heading("Theme".to_string()));
    entries.extend(Scheme::ALL.into_iter().map(|scheme| {
        radio(scheme.title(), scheme == current.scheme, None, move || {
            state.appearance.update(|appearance| appearance.scheme = scheme);
        })
    }));
    entries.push(Entry::Separator);
    entries.push(Entry::Heading("Your View".to_string()));
    let power = state.shows_untracked(Feature::Display) && state.preview.get_untracked().is_none();
    entries.push(check("Power Tools", power, move || state.set_power_tools(!power)));
    entries.push(action("What's in Your View…", move || state.dialog.set(Some(Dialog::YourView { raised: false }))));
    if state.is_admin() {
        let previewing = state.preview.get_untracked();
        let choices = std::iter::once((None, "Off (see everything)"))
            .chain(Level::ALL.into_iter().map(|level| (Some(level), level.title())))
            .map(|(level, title)| radio(title, level == previewing, None, move || state.preview.set(level)))
            .collect();
        entries.push(submenu("Preview As", choices));
    }
    entries
}

fn submenu(label: &str, entries: Vec<Entry>) -> Entry {
    Entry::Submenu { label: label.to_string(), entries }
}

fn check(label: &str, checked: bool, run: impl Fn() + Send + Sync + 'static) -> Entry {
    Entry::Check { label: label.to_string(), checked, run: Callback::new(move |()| run()) }
}

/// Type and Priority flat; Labels, Module and Device Type behind submenus, so a label named like a type isn't a
/// second item until asked for.
fn filters_entries(state: State) -> Vec<Entry> {
    let chosen = state.filters.get_untracked();
    let scope = state.scope.get_untracked();
    let mut entries = vec![Entry::Heading("Type".to_string())];
    entries.extend(Kind::ALL.into_iter().map(|kind| {
        check(kind.title(), chosen.kinds.contains(&kind), move || {
            state.filters.update(|filters| filters.toggle_kind(kind));
        })
    }));
    entries.push(Entry::Separator);
    entries.push(Entry::Heading("Priority".to_string()));
    entries.extend(Priority::ALL.into_iter().map(|priority| {
        check(priority_name(priority), chosen.priorities.contains(&priority), move || {
            state.filters.update(|filters| filters.toggle_priority(priority));
        })
    }));

    let labels = state.labels.get_untracked();
    let modules = state.modules.get_untracked();
    let device_types = crate::devices::labels(&untrack(|| state.device_types()));
    if !labels.is_empty() || !modules.is_empty() || !device_types.is_empty() {
        entries.push(Entry::Separator);
    }
    if !labels.is_empty() {
        let choices = labels
            .into_iter()
            .map(|label| {
                check(&label.name, chosen.labels.contains(&label.id), move || {
                    state.filters.update(|filters| filters.toggle_label(&label.id));
                })
            })
            .collect();
        entries.push(submenu("Labels", choices));
    }
    if !modules.is_empty() {
        let any = !matches!(scope, Some(Scope::Module(_)));
        let mut choices = vec![radio("Any", any, None, move || state.set_scope(None))];
        choices.extend(modules.into_iter().map(|module| {
            let checked = scope == Some(Scope::Module(module.id.clone()));
            radio(&module.name, checked, None, move || state.set_scope(Some(Scope::Module(module.id.clone()))))
        }));
        entries.push(submenu("Module", choices));
    }
    if !device_types.is_empty() {
        let choices = device_types
            .into_iter()
            .map(|label| {
                check(&label.clone(), chosen.device_types.contains(&label), move || {
                    state.filters.update(|filters| filters.toggle_device_type(&label));
                })
            })
            .collect();
        entries.push(submenu("Device Type", choices));
    }
    entries
}

fn display_entries(state: State) -> Vec<Entry> {
    let current = state.display.get_untracked();
    let toggle = |label: &str, checked: bool, field: fn(&mut Display) -> &mut bool| {
        check(label, checked, move || {
            state.display.update(|display| {
                let value = field(display);
                *value = !*value;
            });
        })
    };
    let mut entries = vec![
        Entry::Heading("Show on cards".to_string()),
        toggle("ID", current.show_id, |display| &mut display.show_id),
        toggle("Priority", current.show_priority, |display| &mut display.show_priority),
        toggle("Due date", current.show_due, |display| &mut display.show_due),
        toggle("Labels", current.show_labels, |display| &mut display.show_labels),
        toggle("Module", current.show_module, |display| &mut display.show_module),
        toggle("Assignee", current.show_assignee, |display| &mut display.show_assignee),
        Entry::Separator,
        toggle("Backlog", current.show_backlog, |display| &mut display.show_backlog),
        toggle("Highlight new items", current.highlight_new, |display| &mut display.highlight_new),
        Entry::Separator,
        Entry::Heading("Density".to_string()),
    ];
    entries.extend(Density::ALL.into_iter().map(|density| {
        radio(density.title(), density == current.density, None, move || {
            state.display.update(|display| display.density = density);
        })
    }));
    entries.push(Entry::Separator);
    entries.push(Entry::Heading("Rows".to_string()));
    entries.extend(Rows::ALL.into_iter().map(|rows| {
        radio(rows.title(), rows == current.rows, None, move || {
            state.display.update(|display| display.rows = rows);
        })
    }));
    entries.push(Entry::Separator);
    entries.push(Entry::Heading("Done lanes".to_string()));
    entries.extend(DoneLanes::ALL.into_iter().map(|lanes| {
        radio(lanes.title(), lanes == current.done_lanes, None, move || {
            state.display.update(|display| display.done_lanes = lanes);
        })
    }));
    entries.push(Entry::Separator);
    entries.push(Entry::Heading("Done items shown".to_string()));
    entries.extend(DoneWindow::ALL.into_iter().map(|window| {
        radio(window.title(), window == current.done_window, None, move || {
            state.display.update(|display| display.done_window = window);
        })
    }));
    entries
}

fn sort_entries(state: State) -> Vec<Entry> {
    let current = state.sort.get_untracked();
    Sort::ALL.into_iter().map(|sort| radio(sort.title(), sort == current, None, move || state.sort.set(sort))).collect()
}

fn change(state: State, method: &'static str, arguments: Value) {
    state.change(method, arguments, |_| {});
}

/// What the menus and the palette's commands both do.
pub(super) fn move_to_lane(state: State, task_id: &str, lane_id: &str) {
    change(state, "move_task", json!({ "id": task_id, "lane_id": lane_id, "index": 0 }));
}

pub(super) fn set_priority(state: State, task: &Task, priority: Priority) {
    change(state, "update_task", task.update_arguments(&Edit::Priority(priority)));
}

pub(super) fn assign(state: State, task_id: &str, name: String) {
    change(state, "set_task_assignee", json!({ "id": task_id, "assignee": name }));
}

/// Moves the item to another project, where it gets that project's next number. It leaves this
/// board, so its panel closes and a note says where it went.
pub(super) fn move_to_project(state: State, task_id: &str, project_id: &str) {
    close_panel_of(state, task_id);
    let key = state.project_key(project_id);
    let name = project_name(state, project_id);
    state.change("move_task_to_project", json!({ "id": task_id, "project_id": project_id }), move |moved| {
        let number = moved.get("number").and_then(Value::as_i64).unwrap_or_default();
        state.notify(format!("Moved to {name} as {key}-{number}"));
    });
}

/// Opens New Work Item in `project_id`, filled from the item `task_id` and linked to it: the new
/// item's notes name it, and its notes get a checklist line for the new one.
pub(super) fn create_linked(state: State, task_id: &str, project_id: &str) {
    let Some(task) = find_task(state, task_id) else { return };
    let link = Link {
        task_id: task.data.id.clone(),
        source_project_id: task.data.project_id.clone(),
        shown_id: display_id(state, &task),
        title: task.data.title.clone(),
        project_id: project_id.to_string(),
    };
    state.menu.set(None);
    state.searching.set(false);
    state.dialog.set(Some(Dialog::NewWorkItem(Some(link))));
}

pub(super) fn set_pinned(state: State, task_id: &str, pin: bool) {
    let method = if pin { "pin_item" } else { "unpin_item" };
    change(state, method, json!({ "kind": "task", "item_id": task_id }));
}

pub(super) fn copy_id(state: State, shown: String) {
    spawn_local(async move {
        match copy_text(shown.clone()).await {
            Ok(()) => state.notify(format!("Copied {shown}")),
            Err(()) => state.notify(format!("Couldn't copy {shown}")),
        }
    });
}

pub(super) fn archive(state: State, task_id: &str) {
    close_panel_of(state, task_id);
    change(state, "archive_task", json!({ "id": task_id }));
}

pub(super) fn ask_delete(state: State, task_id: &str) {
    state.dialog.set(Some(Dialog::DeleteTask(task_id.to_string())));
}

pub(super) fn open_settings(state: State, project_id: String) {
    state.dialog.set(Some(Dialog::ProjectSettings(project_id)));
}

pub(super) fn open_theme(state: State, project_id: String) {
    state.dialog.set(Some(Dialog::ThemeEditor(project_id)));
}

pub(super) fn new_module(state: State) {
    state.dialog.set(Some(Dialog::ModuleEditor(None)));
}

pub(super) fn rename_project(state: State) {
    state.renaming_project.set(true);
}

fn lane_entries(state: State, lane_id: &str) -> Vec<Entry> {
    let lanes = state.lanes.get_untracked();
    let id = lane_id.to_string();
    let move_entry = |label: &str, offset: i32, enabled: bool| {
        let index = lane_move_index(&lanes, lane_id, offset);
        let id = id.clone();
        let run = Callback::new(move |()| {
            if let Some(index) = index {
                change(state, "move_lane", json!({ "id": id, "index": index }));
            }
        });
        Entry::Action { label: label.to_string(), enabled, destructive: false, run }
    };
    let mut entries = Vec::new();
    for item in lane_items(&lanes, lane_id) {
        let id = id.clone();
        match item {
            LaneItem::Rename => {
                entries.push(action("Rename…", move || state.renaming_lane.set(Some(id.clone()))));
                entries.push(Entry::Separator);
            }
            LaneItem::CountsAs { current } => {
                entries.push(Entry::Heading("Counts As".to_string()));
                for status in Status::BOARD {
                    let id = id.clone();
                    entries.push(radio(status.title(), status == current, Some(status), move || {
                        change(state, "set_lane_status", json!({ "id": id, "status": status.word() }));
                    }));
                }
                entries.push(Entry::Note(
                    "Tasks in this lane count as this status in progress, Home, and completion dates.".to_string(),
                ));
                entries.push(Entry::Separator);
            }
            LaneItem::MoveLeft { enabled } => entries.push(move_entry("Move Left", -1, enabled)),
            LaneItem::MoveRight { enabled } => entries.push(move_entry("Move Right", 1, enabled)),
            LaneItem::Delete => {
                entries.push(Entry::Separator);
                entries.push(destructive("Delete Lane…", move || {
                    state.dialog.set(Some(Dialog::DeleteLane(id.clone())));
                }));
            }
        }
    }
    entries
}

fn project_entries(state: State, project_id: &str) -> Vec<Entry> {
    let id = project_id.to_string();
    let mut entries = Vec::new();
    if state.is_admin() {
        entries.push(action("Rename…", move || rename_project(state)));
        entries.push(action("New Module…", move || new_module(state)));
        let (settings, theme) = (id.clone(), id.clone());
        entries.push(action("Project Settings…", move || open_settings(state, settings.clone())));
        entries.push(action("Edit Theme…", move || open_theme(state, theme.clone())));
        entries.push(Entry::Separator);
    }
    entries.push(action("Export Project", move || export_project(state, id.clone())));
    if state.shows_untracked(Feature::Archived) {
        entries.push(action("Archived Items", move || state.open_tab(Tab::Archived)));
    }
    entries
}

fn pin_entries(state: State, pin_id: &str) -> Vec<Entry> {
    let Some(pin) = state.pins.with_untracked(|pins| pins.iter().find(|pin| pin.id == pin_id).cloned()) else {
        return Vec::new();
    };
    vec![action("Unpin from Sidebar", move || {
        change(state, "unpin_item", json!({ "kind": pin.kind.word(), "item_id": pin.item_id }));
    })]
}

fn card_entries(state: State, task_id: &str) -> Vec<Entry> {
    let Some(task) = find_task(state, task_id) else { return Vec::new() };
    let labels = state.labels.get_untracked();
    let me = state.my_name();
    let id = task.data.id.clone();
    let assigning = |name: String| {
        let id = id.clone();
        move || assign(state, &id, name.clone())
    };
    let mut entries = Vec::new();
    let pinned = state.pins.with_untracked(|pins| is_pinned(pins, task_id));
    let (details, linking, pins) = (
        state.shows_untracked(Feature::Details),
        state.shows_untracked(Feature::LinkedItems),
        state.shows_untracked(Feature::ProjectTabs),
    );
    for item in card_items(state.is_admin(), !labels.is_empty(), task.data.assignee == me, pinned) {
        let hidden = match item {
            CardItem::Type | CardItem::Labels => !details,
            CardItem::CreateLinked => !linking,
            CardItem::Pin { .. } => !pins,
            _ => false,
        };
        if hidden {
            continue;
        }
        let id = id.clone();
        match item {
            CardItem::Open => entries.push(action("Open", move || state.selected.set(Some(id.clone())))),
            CardItem::Pin { pinned } => {
                let label = if pinned { "Unpin from Sidebar" } else { "Pin to Sidebar" };
                entries.push(action(label, move || set_pinned(state, &id, !pinned)));
            }
            CardItem::Status => {
                let lanes = state.lanes.with_untracked(|lanes| columns(lanes, &[]));
                let choices = lanes
                    .into_iter()
                    .map(|column| {
                        let id = id.clone();
                        let lane = column.lane;
                        radio(&lane.name, lane.id == task.data.lane_id, Some(lane.status), move || {
                            move_to_lane(state, &id, &lane.id);
                        })
                    })
                    .collect();
                entries.push(submenu("Status", choices));
            }
            CardItem::Priority => {
                let choices = Priority::ALL
                    .into_iter()
                    .map(|priority| {
                        let task = task.clone();
                        let title = crate::filters::priority_name(priority);
                        radio(title, priority == task.data.priority, None, move || set_priority(state, &task, priority))
                    })
                    .collect();
                entries.push(submenu("Priority", choices));
            }
            CardItem::Type => {
                let choices = Kind::ALL
                    .into_iter()
                    .map(|kind| {
                        let task = task.clone();
                        radio(kind.title(), kind == task.data.kind, None, move || {
                            change(state, "update_task", task.update_arguments(&Edit::Kind(kind)));
                        })
                    })
                    .collect();
                entries.push(submenu("Type", choices));
            }
            CardItem::Labels => {
                let choices = labels
                    .iter()
                    .map(|label| {
                        let checked = task.data.label_ids.contains(&label.id);
                        let mut label_ids = task.data.label_ids.clone();
                        if checked {
                            label_ids.retain(|other| other != &label.id);
                        } else {
                            label_ids.push(label.id.clone());
                        }
                        let id = id.clone();
                        let run = Callback::new(move |()| {
                            change(state, "set_task_labels", json!({ "task_id": id, "label_ids": label_ids }));
                        });
                        Entry::Check { label: label.name.clone(), checked, run }
                    })
                    .collect();
                entries.push(submenu("Labels", choices));
            }
            CardItem::AssignToMe => entries.push(action("Assign to me", assigning(me.clone()))),
            CardItem::Assignee => {
                let current = task.data.assignee.clone();
                let mut names: Vec<String> =
                    state.team.with_untracked(|team| team.iter().map(|teammate| teammate.name.clone()).collect());
                if !current.is_empty() && !names.contains(&current) {
                    names.push(current.clone());
                }
                let choices = std::iter::once(String::new())
                    .chain(names)
                    .map(|name| {
                        let label = if name.is_empty() { "Nobody".to_string() } else { name.clone() };
                        let checked = name == current;
                        let run = assigning(name);
                        Entry::Radio { label, checked, icon: None, run: Callback::new(move |()| run()) }
                    })
                    .collect();
                entries.push(submenu("Assignee", choices));
            }
            CardItem::CreateLinked => {
                let projects: Vec<(String, String)> = state.projects.with_untracked(|projects| {
                    projects.iter().map(|project| (project.id.clone(), project.name.clone())).collect()
                });
                let choices = projects
                    .into_iter()
                    .map(|(project_id, name)| {
                        let id = id.clone();
                        action(&format!("{name}…"), move || create_linked(state, &id, &project_id))
                    })
                    .collect();
                entries.push(submenu("Create Linked Item in", choices));
            }
            CardItem::MoveToProject => {
                let others: Vec<(String, String)> = state.projects.with_untracked(|projects| {
                    projects
                        .iter()
                        .filter(|project| project.id != task.data.project_id)
                        .map(|project| (project.id.clone(), project.name.clone()))
                        .collect()
                });
                if !others.is_empty() {
                    let choices = others
                        .into_iter()
                        .map(|(project_id, name)| {
                            let id = id.clone();
                            action(&name, move || move_to_project(state, &id, &project_id))
                        })
                        .collect();
                    entries.push(submenu("Move to Project", choices));
                }
            }
            CardItem::CopyId => {
                entries.push(Entry::Separator);
                let shown = display_id(state, &task);
                entries.push(action("Copy ID", move || copy_id(state, shown.clone())));
                entries.push(Entry::Separator);
            }
            CardItem::Archive => entries.push(action("Archive", move || archive(state, &id))),
            CardItem::Delete => entries.push(destructive("Delete…", move || ask_delete(state, &id))),
        }
    }
    entries
}

fn close_panel_of(state: State, task_id: &str) {
    if state.selected.with_untracked(|selected| selected.as_deref() == Some(task_id)) {
        state.selected.set(None);
    }
}

/// `navigator.clipboard.writeText`, reached by name: a page served without HTTPS has no clipboard.
async fn copy_text(text: String) -> Result<(), ()> {
    let property = |of: &JsValue, name: &str| js_sys::Reflect::get(of, &JsValue::from_str(name)).map_err(drop);
    let window: JsValue = web_sys::window().ok_or(())?.into();
    let clipboard = property(&property(&window, "navigator")?, "clipboard")?;
    if clipboard.is_undefined() || clipboard.is_null() {
        return Err(());
    }
    let write: js_sys::Function = property(&clipboard, "writeText")?.dyn_into().map_err(drop)?;
    let promise: js_sys::Promise =
        write.call1(&clipboard, &JsValue::from_str(&text)).map_err(drop)?.dyn_into().map_err(drop)?;
    JsFuture::from(promise).await.map(drop).map_err(drop)
}

/// The confirm dialog in `state.dialog`.
#[component]
pub fn DialogHost() -> impl IntoView {
    let state = expect_context::<State>();
    // Someone else may delete what the dialog asks about.
    Effect::new(move |_| {
        let gone = state.dialog.with(|dialog| match dialog {
            Some(Dialog::DeleteLane(id)) => !state.lanes.with(|lanes| lanes.iter().any(|lane| &lane.id == id)),
            Some(Dialog::DeleteTask(id)) => find_task(state, id).is_none(),
            Some(Dialog::ModuleEditor(Some(id)) | Dialog::DeleteModule(id)) => {
                !state.modules.with(|modules| modules.iter().any(|module| &module.id == id))
            }
            Some(Dialog::ProjectSettings(id) | Dialog::ThemeEditor(id)) => {
                !state.projects.with(|projects| projects.iter().any(|project| &project.id == id))
            }
            Some(Dialog::YourView { .. } | Dialog::ClearReminder { .. }) => false,
            Some(Dialog::RenamePerson(name)) => {
                !state.team.with(|team| team.iter().any(|teammate| &teammate.name == name))
            }
            // An archived task is never among the board's, so its dialog stays. The new item's form
            // chooses again by itself when something it chose goes.
            Some(
                Dialog::ModuleEditor(None) | Dialog::DeleteArchived { .. } | Dialog::NewWorkItem(_) | Dialog::Shortcuts,
            )
            | None => false,
        });
        if gone {
            state.dialog.set(None);
        }
    });
    view! {
        {move || state.dialog.get().map(|dialog| match dialog {
            Dialog::DeleteLane(id) => view! { <DeleteLane id=id /> }.into_any(),
            Dialog::DeleteTask(id) => view! { <DeleteTask id=id /> }.into_any(),
            Dialog::ModuleEditor(id) => view! { <ModuleEditor id=id /> }.into_any(),
            Dialog::DeleteModule(id) => view! { <DeleteModule id=id /> }.into_any(),
            Dialog::DeleteArchived { id, title } => view! { <DeleteArchived id=id title=title /> }.into_any(),
            Dialog::ProjectSettings(id) => {
                state.is_admin().then(|| view! { <ProjectSettings id=id /> }).into_any()
            }
            Dialog::ThemeEditor(id) => state.is_admin().then(|| view! { <ThemeEditor id=id /> }).into_any(),
            Dialog::NewWorkItem(link) => view! { <NewWorkItem link=link /> }.into_any(),
            Dialog::Shortcuts => view! { <ShortcutsDialog /> }.into_any(),
            Dialog::YourView { raised } => view! { <super::org::YourView raised=raised /> }.into_any(),
            Dialog::RenamePerson(name) => {
                state.is_admin().then(|| view! { <super::org::RenamePerson name=name /> }).into_any()
            }
            Dialog::ClearReminder { task_id, name } => {
                view! { <super::org::ClearReminder task_id=task_id name=name /> }.into_any()
            }
        })}
    }
}

fn find_project(state: State, id: &str) -> Option<Project> {
    state.projects.with_untracked(|projects| projects.iter().find(|project| project.id == id).cloned())
}

/// Closes `dialog` if it is still the one open: an answer can arrive after it was left.
fn close_dialog(state: State, dialog: &Dialog) {
    if state.dialog.with_untracked(|open| open.as_ref() == Some(dialog)) {
        state.dialog.set(None);
    }
}

fn error_line(error: RwSignal<Option<String>>) -> impl IntoView {
    move || error.get().map(|message| view! { <p class="dialog-error" role="alert">{message}</p> })
}

/// A label being edited: as it was when the dialog opened, and as typed since.
#[derive(Clone)]
struct LabelRow {
    original: Label,
    name: RwSignal<String>,
    color: RwSignal<String>,
}

/// The color tokens as a select's options, `current` chosen.
fn color_options(current: &str) -> impl IntoView + use<> {
    Label::COLORS
        .into_iter()
        .map(|color| {
            let mut title = color.to_string();
            title[..1].make_ascii_uppercase();
            let selected = color == current;
            view! { <option value=color selected=selected>{title}</option> }
        })
        .collect_view()
}

/// A project's name, key, description and labels, saved together.
#[component]
fn ProjectSettings(id: String) -> impl IntoView {
    let state = expect_context::<State>();
    let project = find_project(state, &id);
    // Copied once, so a reload doesn't overwrite what is being typed.
    let name = RwSignal::new(project.as_ref().map(|project| project.name.clone()).unwrap_or_default());
    let key = RwSignal::new(project.as_ref().map(|project| project.key.clone()).unwrap_or_default());
    let notes = project.as_ref().and_then(|project| project.other.get("notes")).and_then(Value::as_str);
    let description = RwSignal::new(notes.unwrap_or_default().to_string());
    let labels: Vec<LabelRow> = state.labels.with_untracked(|labels| {
        labels
            .iter()
            .filter(|label| label.project_id == id)
            .map(|label| LabelRow {
                original: label.clone(),
                name: RwSignal::new(label.name.clone()),
                color: RwSignal::new(label.color.clone()),
            })
            .collect()
    });
    let rows = RwSignal::new(labels);
    // Who is on the project, as stored; people off the team stay on it unseen.
    let (stored_lead, stored_members) = state.people.with_untracked(|people| {
        let mine: Vec<&crate::model::ProjectPerson> = people.iter().filter(|person| person.project_id == id).collect();
        let lead =
            mine.iter().find(|person| person.role == crate::model::ProjectRole::Lead).map(|person| person.name.clone());
        let members: Vec<String> = mine
            .iter()
            .filter(|person| person.role == crate::model::ProjectRole::Member)
            .map(|person| person.name.clone())
            .collect();
        (lead.unwrap_or_default(), members)
    });
    let lead = RwSignal::new(stored_lead.clone());
    let members = RwSignal::new(stored_members.clone());
    let stored_people = StoredValue::new((stored_lead, stored_members));
    let new_name = RwSignal::new(String::new());
    let new_color = RwSignal::new("blue".to_string());
    let confirming = RwSignal::new(None::<String>);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let id = StoredValue::new(id);
    let input = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = input.get() {
            let _ = input.focus();
        }
    });
    let cancel = move || state.dialog.set(None);

    let save = move || {
        let project_id = id.get_value();
        let Some(project) = find_project(state, &project_id) else { return };
        if busy.get_untracked() {
            return;
        }
        let edited: Vec<Label> = rows.with_untracked(|rows| {
            rows.iter()
                .map(|row| Label {
                    name: row.name.get_untracked(),
                    color: row.color.get_untracked(),
                    ..row.original.clone()
                })
                .collect()
        });
        let arguments = project.settings_arguments(
            &name.get_untracked(),
            &key.get_untracked(),
            &description.get_untracked(),
            &edited,
            &new_name.get_untracked(),
            &new_color.get_untracked(),
        );
        let people = (lead.get_untracked(), members.get_untracked());
        let people_changed = stored_people.with_value(|stored| *stored != people);
        busy.set(true);
        error.set(None);
        spawn_local(async move {
            // The settings first: a refused key or name leaves everything as it was, people included.
            let saved = match api::call::<Project>("save_project_settings", arguments).await {
                Ok(saved) => saved,
                // The dialog may be gone by now.
                Err(failed) => {
                    error.try_set(Some(failed.message));
                    busy.try_set(false);
                    return;
                }
            };
            if people_changed {
                let (lead, members) = people;
                let arguments = json!({ "project_id": project_id, "lead": lead, "members": members });
                if let Err(failed) = api::call::<Value>("set_project_people", arguments).await {
                    // The rest is saved; the dialog stays open on the people part.
                    error.try_set(Some(failed.message));
                    busy.try_set(false);
                    state.reload_projects();
                    return;
                }
            }
            close_dialog(state, &Dialog::ProjectSettings(project_id.clone()));
            let changed = saved.key != project.key;
            state.reload_projects_then(move || {
                if changed {
                    state.rewrite_address(&project_id, &saved.key);
                }
            });
            state.reload_board();
        });
    };
    let save_on_enter = move |event: web_sys::KeyboardEvent| {
        if event.key() == "Enter" {
            event.prevent_default();
            save();
        }
    };

    let delete = move |label_id: String| {
        busy.set(true);
        error.set(None);
        spawn_local(async move {
            match api::call::<Value>("delete_label", json!({ "id": label_id })).await {
                Ok(_) => {
                    rows.try_update(|rows| rows.retain(|row| row.original.id != label_id));
                    state.refresh();
                }
                Err(failed) => {
                    error.try_set(Some(failed.message));
                }
            }
            confirming.try_set(None);
            busy.try_set(false);
        });
    };

    let label_row = move |row: LabelRow| {
        let LabelRow { original, name, color } = row;
        let label_id = StoredValue::new(original.id);
        let original_name = StoredValue::new(original.name);
        move || {
            let was = original_name.get_value();
            if confirming.with(|confirming| confirming.as_ref() == Some(&label_id.get_value())) {
                view! {
                    <div class="label-confirm">
                        <p>{format!("Delete “{was}”? Work items keep existing; the label is removed from them.")}</p>
                        <div class="dialog-actions">
                            <button type="button" class="button" on:click=move |_| confirming.set(None)>"Cancel"</button>
                            <button
                                type="button"
                                class="button danger"
                                disabled=move || busy.get()
                                on:click=move |_| delete(label_id.get_value())
                            >"Delete Label"</button>
                        </div>
                    </div>
                }
                .into_any()
            } else {
                view! {
                    <div class="label-row">
                        <input
                            class="dialog-input"
                            aria-label=format!("Label name {was}")
                            prop:value=move || name.get()
                            on:input=move |event| name.set(event_target_value(&event))
                            on:keydown=save_on_enter
                        />
                        <span class=move || format!("dot color-{}", color.get()) aria-hidden="true"></span>
                        <select
                            aria-label=format!("Color of {was}")
                            on:change=move |event| color.set(event_target_value(&event))
                        >{color_options(&color.get_untracked())}</select>
                        <button
                            type="button"
                            class="icon"
                            aria-label=format!("Delete label {was}")
                            title=format!("Delete label {was}")
                            on:click=move |_| confirming.set(Some(label_id.get_value()))
                        >"×"</button>
                    </div>
                }
                .into_any()
            }
        }
    };

    view! {
        <div class="overlay tall" on:click=move |_| cancel()>
            <div class="dialog settings-dialog" role="dialog" aria-modal="true" aria-labelledby="dialog-title" on:click=|event| event.stop_propagation()>
                <h2 id="dialog-title">"Project Settings"</h2>
                <label>
                    "Name"
                    <input
                        node_ref=input
                        class="dialog-input"
                        prop:value=move || name.get()
                        on:input=move |event| name.set(event_target_value(&event))
                        on:keydown=save_on_enter
                    />
                </label>
                <div class="key-field">
                    <label>
                        "Key"
                        <input
                            class="dialog-input"
                            prop:value=move || key.get()
                            on:input=move |event| {
                                let input = event_target::<web_sys::HtmlInputElement>(&event);
                                let typed = input.value();
                                let upper = typed.to_uppercase();
                                if upper != typed {
                                    // Setting the value moves the cursor to the end, so it is put back.
                                    let at = input.selection_start().ok().flatten();
                                    input.set_value(&upper);
                                    if let Some(at) = at {
                                        let _ = input.set_selection_range(at, at);
                                    }
                                }
                                key.set(upper);
                            }
                            on:keydown=save_on_enter
                        />
                    </label>
                    <p class="muted">{move || format!("Tasks show as {}-12", key.get())}</p>
                </div>
                <label>
                    "Description"
                    <textarea
                        class="dialog-input"
                        prop:value=move || description.get()
                        on:input=move |event| description.set(event_target_value(&event))
                    ></textarea>
                </label>
                <h3>"People"</h3>
                <p class="muted settings-note">"For organizing only. New work items here start assigned to the lead."</p>
                <label>
                    "Lead"
                    <select
                        class="dialog-input"
                        on:change=move |event| {
                            let chosen = event_target_value(&event);
                            // The lead isn't also a member.
                            members.update(|members| members.retain(|member| *member != chosen));
                            lead.set(chosen);
                        }
                    >
                        <option value="" prop:selected=move || lead.with(String::is_empty)>"Nobody"</option>
                        {move || state.team.get().into_iter().map(|teammate| {
                            let name = teammate.name.clone();
                            let selected = move || lead.with(|lead| *lead == name);
                            view! { <option value=teammate.name.clone() prop:selected=selected>{teammate.name.clone()}</option> }
                        }).collect_view()}
                    </select>
                </label>
                <div class="settings-members" role="group" aria-label="Members">
                    <span class="muted">"Members"</span>
                    {move || state.team.get().into_iter().map(|teammate| {
                        let name = StoredValue::new(teammate.name.clone());
                        let is_lead = move || lead.with(|lead| *lead == name.get_value());
                        let checked = move || is_lead() || members.with(|members| members.contains(&name.get_value()));
                        view! {
                            <label class="member-check">
                                <input
                                    type="checkbox"
                                    prop:checked=checked
                                    disabled=is_lead
                                    on:change=move |event| {
                                        let on = event_target_checked(&event);
                                        let name = name.get_value();
                                        members.update(|members| {
                                            members.retain(|member| *member != name);
                                            if on {
                                                members.push(name);
                                            }
                                        });
                                    }
                                />
                                {teammate.name.clone()}
                            </label>
                        }
                    }).collect_view()}
                </div>
                <h3>"Labels"</h3>
                <div class="label-rows">
                    <For each=move || rows.get() key=|row| row.original.id.clone() children=label_row />
                    <div class="label-row">
                        <input
                            class="dialog-input"
                            aria-label="New label"
                            placeholder="New label"
                            prop:value=move || new_name.get()
                            on:input=move |event| new_name.set(event_target_value(&event))
                            on:keydown=save_on_enter
                        />
                        <span class=move || format!("dot color-{}", new_color.get()) aria-hidden="true"></span>
                        <select aria-label="New label color" on:change=move |event| new_color.set(event_target_value(&event))>
                            {color_options("blue")}
                        </select>
                    </div>
                </div>
                {error_line(error)}
                <div class="dialog-actions">
                    <button type="button" class="button" on:click=move |_| cancel()>"Cancel"</button>
                    <button type="button" class="button primary" disabled=move || busy.get() on:click=move |_| save()>"Save"</button>
                </div>
            </div>
        </div>
    }
}

/// A project's colors, mode, intensity and grain, shown on the page as they are edited.
#[component]
fn ThemeEditor(id: String) -> impl IntoView {
    let state = expect_context::<State>();
    let draft = find_project(state, &id).map(|project| (id.clone(), ThemeDraft::from_project(&project)));
    state.theme_draft.set(draft);
    // However the editor is left, the saved look comes back.
    on_cleanup(move || state.theme_draft.set(None));
    let id = StoredValue::new(id);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    // Which color a preset sets.
    let focused = RwSignal::new(0_usize);
    let cancel_button = NodeRef::<html::Button>::new();
    Effect::new(move |_| {
        if let Some(button) = cancel_button.get() {
            let _ = button.focus();
            // Focusing the last control scrolls a tall dialog to its end on a phone: start at the top.
            if let Ok(Some(dialog)) = button.closest(".dialog") {
                dialog.set_scroll_top(0);
            }
        }
    });
    let cancel = move || state.dialog.set(None);

    fn read<T: Default>(state: State, of: impl Fn(&ThemeDraft) -> T) -> T {
        state.theme_draft.with(|draft| draft.as_ref().map(|(_, draft)| of(draft)).unwrap_or_default())
    }
    fn edit(state: State, change: impl FnOnce(&mut ThemeDraft)) {
        state.theme_draft.update(|draft| {
            if let Some((_, draft)) = draft {
                change(draft);
            }
        });
    }
    // Only the number of colors redraws the inputs: a redraw would close an open color picker.
    let count = Memo::new(move |_| read(state, |draft| draft.colors.len()));

    let color_row = move |index: usize| {
        let number = index + 1;
        view! {
            <div class="color-row">
                <label>
                    {format!("Color {number}")}
                    <input
                        type="color"
                        prop:value=move || read(state, |draft| draft.colors.get(index).cloned().unwrap_or_default())
                        on:focus=move |_| focused.set(index)
                        on:click=move |_| focused.set(index)
                        on:input=move |event| {
                            let value = event_target_value(&event);
                            edit(state, move |draft| {
                                if let Some(color) = draft.colors.get_mut(index) {
                                    *color = value;
                                }
                            });
                        }
                    />
                </label>
                <button
                    type="button"
                    class="icon"
                    aria-label=format!("Remove color {number}")
                    title=format!("Remove color {number}")
                    disabled={move || count.get() <= 1}
                    on:click=move |_| {
                        if focused.get_untracked() > index {
                            focused.update(|focused| *focused -= 1);
                        }
                        edit(state, move |draft| draft.remove_color(index));
                    }
                >"×"</button>
            </div>
        }
    };
    let mode_radio = move |mode: ThemeMode, title: &'static str| {
        view! {
            <label>
                <input
                    type="radio"
                    name="theme-mode"
                    prop:checked=move || state.theme_draft.with(|draft| draft.as_ref().is_some_and(|(_, draft)| draft.mode == mode))
                    on:change=move |_| edit(state, move |draft| draft.mode = mode)
                />
                {title}
            </label>
        }
    };

    let save = move || {
        let project_id = id.get_value();
        let Some(project) = find_project(state, &project_id) else { return };
        let Some((_, draft)) = state.theme_draft.get_untracked() else { return };
        busy.set(true);
        error.set(None);
        spawn_local(async move {
            match api::call::<Project>("update_project", project.theme_arguments(&draft)).await {
                Ok(saved) => {
                    // The new look goes into the list first, so the old one never flashes back.
                    state.projects.update(|projects| {
                        if let Some(project) = projects.iter_mut().find(|project| project.id == saved.id) {
                            project.theme_colors = saved.theme_colors;
                            project.theme_mode = saved.theme_mode;
                            project.theme_intensity = saved.theme_intensity;
                            project.theme_grain = saved.theme_grain;
                        }
                    });
                    close_dialog(state, &Dialog::ThemeEditor(project_id));
                    state.reload_projects();
                }
                Err(failed) => {
                    error.try_set(Some(failed.message));
                    busy.try_set(false);
                }
            }
        });
    };

    view! {
        <div class="overlay theme-overlay" on:click=move |_| cancel()>
            <div class="dialog theme-dialog" role="dialog" aria-modal="true" aria-labelledby="dialog-title" on:click=|event| event.stop_propagation()>
                <h2 id="dialog-title">"Edit Theme"</h2>
                <div class="color-rows">
                    {move || (0..count.get()).map(color_row).collect_view()}
                </div>
                <button
                    type="button"
                    class="button add-color"
                    disabled={move || count.get() >= 3}
                    on:click=move |_| edit(state, |draft| draft.add_color())
                >"Add color"</button>
                <div class="presets">
                    {PRESETS.into_iter().map(|preset| view! {
                        <button
                            type="button"
                            class="preset"
                            aria-label=format!("Use {preset}")
                            title=format!("Use {preset}")
                            style=format!("background: {preset}")
                            on:click=move |_| {
                                let index = focused.get_untracked();
                                edit(state, move |draft| {
                                    let last = draft.colors.len().saturating_sub(1);
                                    if let Some(color) = draft.colors.get_mut(index.min(last)) {
                                        *color = preset.to_ascii_lowercase();
                                    }
                                });
                            }
                        ></button>
                    }).collect_view()}
                </div>
                <fieldset>
                    <legend>"Mode"</legend>
                    {mode_radio(ThemeMode::Auto, "Auto")}
                    {mode_radio(ThemeMode::Light, "Light")}
                    {mode_radio(ThemeMode::Dark, "Dark")}
                </fieldset>
                <label>
                    "Intensity"
                    <input
                        type="range"
                        min="0"
                        max="100"
                        step="1"
                        prop:value=move || read(state, |draft| draft.intensity).to_string()
                        on:input=move |event| {
                            if let Ok(value) = event_target_value(&event).parse::<i64>() {
                                edit(state, move |draft| draft.intensity = value);
                            }
                        }
                    />
                </label>
                <label>
                    "Grain"
                    <input
                        type="range"
                        min="0"
                        max="100"
                        step="1"
                        prop:value=move || read(state, |draft| draft.grain).to_string()
                        on:input=move |event| {
                            if let Ok(value) = event_target_value(&event).parse::<i64>() {
                                edit(state, move |draft| draft.grain = value);
                            }
                        }
                    />
                </label>
                {error_line(error)}
                <div class="dialog-actions">
                    <button type="button" class="button" node_ref=cancel_button on:click=move |_| cancel()>"Cancel"</button>
                    <button type="button" class="button primary" disabled=move || busy.get() on:click=move |_| save()>"Save"</button>
                </div>
            </div>
        </div>
    }
}

/// A new module (`id` None), or an existing one's name and description.
#[component]
fn ModuleEditor(id: Option<String>) -> impl IntoView {
    let state = expect_context::<State>();
    let editing = id.is_some();
    let find =
        move |id: &str| state.modules.with_untracked(|modules| modules.iter().find(|module| module.id == id).cloned());
    let module = id.as_deref().and_then(find).unwrap_or_default();
    let name = RwSignal::new(module.name);
    let description = RwSignal::new(module.description);
    let id = StoredValue::new(id);
    let input = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = input.get() {
            let _ = input.focus();
        }
    });
    let blank = move || name.with(|name| name.trim().is_empty());
    let save = move || {
        let typed = name.get_untracked().trim().to_string();
        let about = description.get_untracked().trim().to_string();
        if typed.is_empty() {
            return;
        }
        let (method, arguments) = match id.get_value() {
            Some(id) => {
                let Some(module) = find(&id) else { return };
                ("update_module", module.update_arguments(&typed, &about))
            }
            None => {
                let Some(project_id) = state.project_id.get_untracked() else { return };
                ("create_module", json!({ "project_id": project_id, "name": typed, "description": about }))
            }
        };
        state.dialog.set(None);
        change(state, method, arguments);
    };
    view! {
        <div class="overlay" on:click=move |_| state.dialog.set(None)>
            <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dialog-title" on:click=|event| event.stop_propagation()>
                <h2 id="dialog-title">{if editing { "Edit Module" } else { "New Module" }}</h2>
                <label>
                    "Name"
                    <input
                        node_ref=input
                        class="dialog-input"
                        placeholder="Onboarding"
                        prop:value=move || name.get()
                        on:input=move |event| name.set(event_target_value(&event))
                        on:keydown=move |event| if event.key() == "Enter" {
                            event.prevent_default();
                            save();
                        }
                    />
                </label>
                <label>
                    "Description"
                    <textarea
                        class="dialog-input"
                        placeholder="What this module delivers"
                        prop:value=move || description.get()
                        on:input=move |event| description.set(event_target_value(&event))
                    ></textarea>
                </label>
                <div class="dialog-actions">
                    <button type="button" class="button" on:click=move |_| state.dialog.set(None)>"Cancel"</button>
                    <button type="button" class="button primary" disabled=blank on:click=move |_| save()>
                        {if editing { "Save" } else { "Create" }}
                    </button>
                </div>
            </div>
        </div>
    }
}

#[component]
fn DeleteModule(id: String) -> impl IntoView {
    let state = expect_context::<State>();
    let title_id = id.clone();
    let name = move || {
        state.modules.with(|modules| {
            modules.iter().find(|module| module.id == title_id).map(|module| module.name.clone()).unwrap_or_default()
        })
    };
    let cancel = NodeRef::<html::Button>::new();
    Effect::new(move |_| {
        if let Some(cancel) = cancel.get() {
            let _ = cancel.focus();
        }
    });
    view! {
        <div class="overlay" on:click=move |_| state.dialog.set(None)>
            <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dialog-title" on:click=|event| event.stop_propagation()>
                <h2 id="dialog-title">{move || format!("Delete the “{}” module?", name())}</h2>
                <p>"Its work items stay, without a module."</p>
                <div class="dialog-actions">
                    <button type="button" class="button" node_ref=cancel on:click=move |_| state.dialog.set(None)>"Cancel"</button>
                    <button type="button" class="button danger" on:click=move |_| {
                        state.dialog.set(None);
                        change(state, "delete_module", json!({ "id": id }));
                    }>"Delete Module"</button>
                </div>
            </div>
        </div>
    }
}

#[component]
fn DeleteArchived(id: String, title: String) -> impl IntoView {
    let state = expect_context::<State>();
    let cancel = NodeRef::<html::Button>::new();
    Effect::new(move |_| {
        if let Some(cancel) = cancel.get() {
            let _ = cancel.focus();
        }
    });
    view! {
        <div class="overlay" on:click=move |_| state.dialog.set(None)>
            <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dialog-title" on:click=|event| event.stop_propagation()>
                <h2 id="dialog-title">{format!("Delete “{title}”?")}</h2>
                <p>"You can't undo this."</p>
                <div class="dialog-actions">
                    <button type="button" class="button" node_ref=cancel on:click=move |_| state.dialog.set(None)>"Cancel"</button>
                    <button type="button" class="button danger" on:click=move |_| {
                        state.dialog.set(None);
                        change(state, "delete_task", json!({ "id": id }));
                    }>"Delete Task"</button>
                </div>
            </div>
        </div>
    }
}

#[component]
fn DeleteLane(id: String) -> impl IntoView {
    let state = expect_context::<State>();
    let chosen = RwSignal::new(state.lanes.with_untracked(|lanes| delete_target(lanes, &id)).unwrap_or_default());
    let select = NodeRef::<html::Select>::new();
    Effect::new(move |_| {
        if let Some(select) = select.get() {
            let _ = select.focus();
        }
    });
    let (title_id, options_id, delete_id) = (id.clone(), id.clone(), id);
    view! {
        <div class="overlay" on:click=move |_| state.dialog.set(None)>
            <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dialog-title" on:click=|event| event.stop_propagation()>
                <h2 id="dialog-title">{move || format!("Delete the “{}” lane?", lane_name(state, &title_id))}</h2>
                <label>
                    "Move its tasks to"
                    <select node_ref=select on:change=move |event| chosen.set(event_target_value(&event))>
                        {move || {
                            let others = state.lanes.with(|lanes| other_lanes(lanes, &options_id));
                            // The chosen lane may be gone since the dialog opened.
                            if !others.iter().any(|lane| lane.id == chosen.get_untracked()) {
                                let target = state.lanes.with_untracked(|lanes| delete_target(lanes, &options_id));
                                chosen.set(target.unwrap_or_default());
                            }
                            others.into_iter().map(|lane| {
                                let selected = lane.id == chosen.get_untracked();
                                view! { <option value=lane.id prop:selected=selected>{lane.name}</option> }
                            }).collect_view()
                        }}
                    </select>
                </label>
                <div class="dialog-actions">
                    <button type="button" class="button" on:click=move |_| state.dialog.set(None)>"Cancel"</button>
                    <button type="button" class="button danger" on:click=move |_| {
                        let move_tasks_to = chosen.get_untracked();
                        state.dialog.set(None);
                        change(state, "delete_lane", json!({ "id": delete_id, "move_tasks_to": move_tasks_to }));
                    }>"Delete Lane"</button>
                </div>
            </div>
        </div>
    }
}

#[component]
fn DeleteTask(id: String) -> impl IntoView {
    let state = expect_context::<State>();
    let shown = find_task(state, &id).map(|task| display_id(state, &task)).unwrap_or_default();
    let cancel = NodeRef::<html::Button>::new();
    Effect::new(move |_| {
        if let Some(cancel) = cancel.get() {
            let _ = cancel.focus();
        }
    });
    view! {
        <div class="overlay" on:click=move |_| state.dialog.set(None)>
            <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dialog-title" on:click=|event| event.stop_propagation()>
                <p id="dialog-title">{format!("Delete {shown} for good? This can't be undone.")}</p>
                <div class="dialog-actions">
                    <button type="button" class="button" node_ref=cancel on:click=move |_| state.dialog.set(None)>"Cancel"</button>
                    <button type="button" class="button danger" on:click=move |_| {
                        state.dialog.set(None);
                        close_panel_of(state, &id);
                        change(state, "delete_task", json!({ "id": id }));
                    }>"Delete"</button>
                </div>
            </div>
        </div>
    }
}
