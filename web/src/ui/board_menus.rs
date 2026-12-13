//! 🧰 The lane, card, project, and pin menus, and the dialogs.

use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

use super::menu::{Entry, MenuMemory, PopupMenu};
use super::sidebar::export_project;
use super::{Dialog, MenuKind, OpenMenu, State, Tab};
use crate::appearance::{Scheme, Surface};
use crate::board::{columns, delete_target, lane_move_index, other_lanes};
use crate::menu::{Anchor, CardItem, LaneItem, card_items, lane_items};
use crate::model::{Edit, Kind, Label, Lane, Priority, Status, Task, Teammate};
use crate::spaces::is_pinned;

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
                MenuKind::Appearance => false,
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
            MenuKind::Lane(_) | MenuKind::Project(_) | MenuKind::Pin(_) | MenuKind::Appearance => {
                (None, Vec::new(), Vec::new())
            }
        };
        let pinned = match &open.kind {
            MenuKind::Card(id) => state.pins.with(|pins| is_pinned(pins, id)),
            _ => false,
        };
        let project = match &open.kind {
            MenuKind::Project(id) => project_name(state, id),
            _ => String::new(),
        };
        Some(Shown { open, lanes: state.lanes.get(), task, labels, team, pinned, project })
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
    entries
}

fn submenu(label: &str, entries: Vec<Entry>) -> Entry {
    Entry::Submenu { label: label.to_string(), entries }
}

fn change(state: State, method: &'static str, arguments: Value) {
    state.change(method, arguments, |_| {});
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
        entries.push(action("Rename…", move || state.renaming_project.set(true)));
        entries.push(action("New Module…", move || state.dialog.set(Some(Dialog::ModuleEditor(None)))));
        entries.push(Entry::Separator);
    }
    entries.push(action("Export Project", move || export_project(state, id.clone())));
    entries.push(action("Archived Items", move || state.open_tab(Tab::Archived)));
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
    let assign = |name: String| {
        let id = id.clone();
        move || change(state, "set_task_assignee", json!({ "id": id, "assignee": name }))
    };
    let mut entries = Vec::new();
    let pinned = state.pins.with_untracked(|pins| is_pinned(pins, task_id));
    for item in card_items(state.is_admin(), !labels.is_empty(), task.data.assignee == me, pinned) {
        let id = id.clone();
        match item {
            CardItem::Open => entries.push(action("Open", move || state.selected.set(Some(id.clone())))),
            CardItem::Pin { pinned } => {
                let (label, method) =
                    if pinned { ("Unpin from Sidebar", "unpin_item") } else { ("Pin to Sidebar", "pin_item") };
                entries.push(action(label, move || change(state, method, json!({ "kind": "task", "item_id": id }))));
            }
            CardItem::Status => {
                let lanes = state.lanes.with_untracked(|lanes| columns(lanes, &[]));
                let choices = lanes
                    .into_iter()
                    .map(|column| {
                        let id = id.clone();
                        let lane = column.lane;
                        radio(&lane.name, lane.id == task.data.lane_id, Some(lane.status), move || {
                            change(state, "move_task", json!({ "id": id, "lane_id": lane.id, "index": 0 }));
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
                        let title = if priority == Priority::None { "None" } else { priority.title() };
                        radio(title, priority == task.data.priority, None, move || {
                            change(state, "update_task", task.update_arguments(&Edit::Priority(priority)));
                        })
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
            CardItem::AssignToMe => entries.push(action("Assign to me", assign(me.clone()))),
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
                        let run = assign(name);
                        Entry::Radio { label, checked, icon: None, run: Callback::new(move |()| run()) }
                    })
                    .collect();
                entries.push(submenu("Assignee", choices));
                entries.push(Entry::Separator);
            }
            CardItem::CopyId => {
                let shown = display_id(state, &task);
                entries.push(action("Copy ID", move || {
                    let shown = shown.clone();
                    spawn_local(async move {
                        match copy_text(shown.clone()).await {
                            Ok(()) => state.notify(format!("Copied {shown}")),
                            Err(()) => state.notify(format!("Couldn't copy {shown}")),
                        }
                    });
                }));
                entries.push(Entry::Separator);
            }
            CardItem::Archive => entries.push(action("Archive", move || {
                close_panel_of(state, &id);
                change(state, "archive_task", json!({ "id": id }));
            })),
            CardItem::Delete => entries.push(destructive("Delete…", move || {
                state.dialog.set(Some(Dialog::DeleteTask(id.clone())));
            })),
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
            // An archived task is never among the board's, so its dialog stays.
            Some(Dialog::ModuleEditor(None) | Dialog::DeleteArchived { .. }) | None => false,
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
        })}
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
