//! 🔎 Ctrl K: the commands that fit, and search of work items in every project.

use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::json;
use wasm_bindgen::JsCast;

use super::sidebar::export_project;
use super::{Layout, Page, State, Tab, board_menus, keys};
use crate::api;
use crate::board::columns;
use crate::commands::{self, Action, Command, Context, OpenItem, ProjectRef, ShowAs};
use crate::level::Feature;
use crate::model::Task;
use crate::spaces::is_pinned;

const RESULT_LIMIT: u32 = 20;

/// The work item open in the panel, as the commands need it.
pub(super) fn open_item(state: State) -> Option<OpenItem> {
    let task = state.find_task(&state.selected.get()?)?;
    let data = &task.data;
    // Until its project is loaded, the page holds another project's lanes.
    let loaded = state.lanes_of.with(|loaded| loaded.as_ref() == Some(&data.project_id));
    let lanes = if loaded { state.lanes.with(|lanes| columns(lanes, &[])) } else { Vec::new() };
    Some(OpenItem {
        task_id: data.id.clone(),
        project_id: data.project_id.clone(),
        shown_id: task.display_id(&state.project_key(&data.project_id)),
        lane_id: data.lane_id.clone(),
        status: data.status,
        priority: data.priority,
        assignee: data.assignee.clone(),
        pinned: state.pins.with(|pins| is_pinned(pins, &data.id)),
        lanes: lanes.into_iter().map(|column| column.lane).collect(),
    })
}

fn context(state: State) -> Context {
    let projects: Vec<ProjectRef> = state.projects.with(|projects| {
        projects
            .iter()
            .map(|project| ProjectRef { id: project.id.clone(), name: project.name.clone(), key: project.key.clone() })
            .collect()
    });
    let current_project_id = state.project_id.get();
    let project_page = (state.page.get() == Page::Project)
        .then(|| projects.iter().find(|project| Some(&project.id) == current_project_id.as_ref()).cloned())
        .flatten();
    Context {
        admin: state.is_admin(),
        project_page,
        current_project_id,
        projects,
        team: state.team.with(|team| team.iter().map(|teammate| teammate.name.clone()).collect()),
        appearance: state.appearance.get(),
        item: open_item(state),
        sidebar_hidden: state.sidebar_hidden.get(),
        sort: state.shows(Feature::Filters).then(|| state.shown_sort()),
    }
}

/// Closes the palette, then does what the command says, the way its button or menu item does.
pub(super) fn run_command(state: State, action: Action) {
    state.searching.set(false);
    match action {
        Action::NewWorkItem => state.open_new_work_item(),
        Action::NewProject => {
            // The name field is in the sidebar.
            state.set_sidebar_hidden(false);
            state.adding_project.set(true);
        }
        Action::Home => state.open_page(Page::Home),
        Action::MyWork => state.open_page(Page::MyWork),
        Action::Team => state.open_page(Page::Team),
        Action::Organization => state.open_page(Page::Organization),
        Action::AllProjects => state.open_all_projects(),
        Action::Rename(_) => keys::rename(state),
        Action::ToggleSidebar => state.set_sidebar_hidden(!state.sidebar_hidden.get_untracked()),
        Action::Shortcuts => keys::show_shortcuts(state),
        Action::SwitchTo(id) => state.switch_project(id),
        Action::Surface(surface) => state.appearance.update(|appearance| appearance.surface = surface),
        Action::Scheme(scheme) => state.appearance.update(|appearance| appearance.scheme = scheme),
        Action::OpenTab(tab) => state.open_tab(tab),
        Action::ShowAs(shown) => {
            state.layout.set(match shown {
                ShowAs::Board => Layout::Board,
                ShowAs::List => Layout::List,
            });
            if state.tab.get_untracked() != Tab::Board {
                state.open_tab(Tab::Board);
            }
        }
        Action::Sort(sort) => {
            state.sort.set(sort);
            if state.tab.get_untracked() != Tab::Board {
                state.open_tab(Tab::Board);
            }
        }
        Action::ProjectSettings(id) => board_menus::open_settings(state, id),
        Action::EditTheme(id) => board_menus::open_theme(state, id),
        Action::RenameProject => {
            // As above; a field that can't take focus would never close.
            state.set_sidebar_hidden(false);
            board_menus::rename_project(state);
        }
        Action::NewModule => board_menus::new_module(state),
        Action::Export(id) => export_project(state, id),
        Action::MarkDone { task_id, lane_id } | Action::MoveTo { task_id, lane_id } => {
            board_menus::move_to_lane(state, &task_id, &lane_id);
        }
        Action::SetPriority { task_id, priority } => match state.find_task(&task_id) {
            Some(task) => board_menus::set_priority(state, &task, priority),
            None => state.notify("That item is no longer loaded".to_string()),
        },
        Action::Assign { task_id, name } => board_menus::assign(state, &task_id, name),
        Action::Unassign(id) => board_menus::assign(state, &id, String::new()),
        Action::MoveToProject { task_id, project_id } => board_menus::move_to_project(state, &task_id, &project_id),
        Action::CreateLinked { task_id, project_id } => board_menus::create_linked(state, &task_id, &project_id),
        Action::CopyId(shown) => board_menus::copy_id(state, shown),
        Action::Archive(id) => board_menus::archive(state, &id),
        Action::Pin(id) => board_menus::set_pinned(state, &id, true),
        Action::Unpin(id) => board_menus::set_pinned(state, &id, false),
        Action::Delete(id) => board_menus::ask_delete(state, &id),
    }
}

/// Gives an open palette the keys back: a click on a heading leaves them with the page.
pub(super) fn focus_input() {
    let input = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector(".palette input").ok().flatten())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(input) = input {
        let _ = input.focus();
    }
}

fn option_id(index: usize) -> String {
    format!("palette-option-{index}")
}

/// Brings row `index` into the list's view.
fn reveal(index: usize) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else { return };
    // Above the first row is its heading.
    if index == 0 {
        if let Some(list) = document.get_element_by_id("palette-list") {
            list.set_scroll_top(0);
        }
        return;
    }
    let Some(row) = document.get_element_by_id(&option_id(index)) else { return };
    let options = web_sys::ScrollIntoViewOptions::new();
    options.set_block(web_sys::ScrollLogicalPosition::Nearest);
    row.scroll_into_view_with_scroll_into_view_options(&options);
}

#[component]
pub fn SearchPalette() -> impl IntoView {
    let state = expect_context::<State>();
    let query = RwSignal::new(String::new());
    let results = RwSignal::new(Vec::<Task>::new());
    let latest = RwSignal::new(0_u64);
    let highlighted = RwSignal::new(0_usize);
    // Whether the work-item search for what is typed has answered.
    let searched = RwSignal::new(false);
    let input = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = input.get() {
            let _ = input.focus();
        }
    });

    let listed = Memo::new(move |_| {
        // Without power tools the palette only finds work items.
        if !state.shows(Feature::Commands) {
            return Vec::new();
        }
        query.with(|query| commands::matching(commands::available(&context(state)), query))
    });
    let count = Memo::new(move |_| listed.with(Vec::len) + results.with(Vec::len));
    // Results that arrive later keep the place, as far as the list goes.
    let active = Memo::new(move |_| highlighted.get().min(count.get().saturating_sub(1)));

    let search = move |typed: String| {
        query.set(typed.clone());
        highlighted.set(0);
        searched.set(false);
        reveal(0);
        latest.update(|count| *count += 1);
        let asked = latest.get_untracked();
        if typed.trim().is_empty() {
            results.set(Vec::new());
            return;
        }
        spawn_local(async move {
            let found = api::call::<Vec<Task>>("search_tasks", json!({ "query": typed, "limit": RESULT_LIMIT })).await;
            if latest.try_get_untracked() != Some(asked) {
                return;
            }
            match found {
                Ok(found) => results.set(found),
                Err(error) => state.report(error),
            }
            searched.set(true);
        });
    };
    let open = move |task: Task| {
        state.searching.set(false);
        state.open_project(task.data.project_id.clone());
        state.selected.set(Some(task.data.id));
    };
    // Commands come first, then work items.
    let choose = move |index: usize| {
        let commands = listed.get_untracked();
        if let Some(command) = commands.get(index) {
            run_command(state, command.action.clone());
        } else if let Some(at) = index.checked_sub(commands.len())
            && let Some(task) = results.get_untracked().into_iter().nth(at)
        {
            open(task);
        }
    };
    let keydown = move |event: web_sys::KeyboardEvent| match event.key().as_str() {
        key @ ("ArrowDown" | "ArrowUp") => {
            event.prevent_default();
            let count = count.get_untracked();
            if count > 0 {
                let step = if key == "ArrowDown" { 1 } else { count - 1 };
                let next = (active.get_untracked() + step) % count;
                highlighted.set(next);
                reveal(next);
            }
        }
        "Enter" => {
            event.prevent_default();
            choose(active.get_untracked());
        }
        "Escape" => {
            event.prevent_default();
            event.stop_propagation();
            state.searching.set(false);
        }
        _ => {}
    };

    let row = move |index: usize, content: AnyView| {
        view! {
            <div
                class="palette-option"
                role="option"
                id=option_id(index)
                aria-selected=move || (active.get() == index).to_string()
                on:mousemove=move |_| highlighted.set(index)
                // Focus stays in the input.
                on:mousedown=|event| event.prevent_default()
                on:click=move |_| choose(index)
            >{content}</div>
        }
    };
    let section = |heading: &'static str, rows: AnyView| {
        view! {
            <div role="group" aria-label=heading>
                <div class="palette-heading" aria-hidden="true">{heading}</div>
                {rows}
            </div>
        }
    };
    let command_rows = move |commands: Vec<Command>| {
        let rows = commands.into_iter().enumerate().map(|(index, command)| {
            let content = view! {
                <span class="palette-title">{command.title}</span>
                {command.shortcut.map(|shortcut| view! { <kbd>{shortcut}</kbd> })}
            };
            row(index, content.into_any())
        });
        rows.collect_view().into_any()
    };
    let item_rows = move |offset: usize, tasks: Vec<Task>| {
        let rows = tasks.into_iter().enumerate().map(|(index, task)| {
            let shown = task.display_id(&state.project_key(&task.data.project_id));
            let content = view! {
                <span class="task-id">{shown}</span>
                <span class="palette-title">{task.data.title}</span>
            };
            row(offset + index, content.into_any())
        });
        rows.collect_view().into_any()
    };

    view! {
        <div class="overlay" on:click=move |_| state.searching.set(false)>
            <div class="palette" role="dialog" aria-modal="true" aria-label="Search" on:click=|event| event.stop_propagation()>
                <input
                    node_ref=input
                    type="search"
                    role="combobox"
                    aria-expanded="true"
                    aria-controls="palette-list"
                    aria-autocomplete="list"
                    aria-activedescendant=move || (count.get() > 0).then(|| option_id(active.get()))
                    aria-label="Search work items or type a command"
                    placeholder=move || if state.shows(Feature::Commands) { "Search work items or type a command" } else { "Search work items" }
                    autocomplete="off"
                    on:input=move |event| search(event_target_value(&event))
                    on:keydown=keydown
                />
                <div class="palette-list" role="listbox" id="palette-list" aria-label="Results">
                    {move || {
                        let commands = listed.get();
                        let offset = commands.len();
                        let commands = (!commands.is_empty()).then(|| section("Commands", command_rows(commands)));
                        let tasks = results.get();
                        let tasks = (!tasks.is_empty()).then(|| section("Work items", item_rows(offset, tasks)));
                        view! { {commands} {tasks} }
                    }}
                </div>
                {move || (searched.get() && count.get() == 0).then(|| view! {
                    <p class="palette-empty" role="status">"No commands or work items match"</p>
                })}
            </div>
        </div>
    }
}
