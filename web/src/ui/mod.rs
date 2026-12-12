//! 🖼️ The views. State lives in [`State`], a set of signals every view reads from context; each
//! change goes to the server and the board reloads from it, so the server stays the one truth.

mod board;
mod panel;
mod search;

use std::time::Duration;

use leptos::ev;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};

use crate::api::{self, ApiError};
use crate::model::{Label, Lane, Me, Module, Project, Role, Task};

/// How often the page asks whether someone else changed the board.
const POLL_INTERVAL: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Board,
    List,
}

#[derive(Clone, Copy)]
pub struct State {
    pub me: RwSignal<Option<Me>>,
    pub projects: RwSignal<Vec<Project>>,
    pub project_id: RwSignal<Option<String>>,
    pub lanes: RwSignal<Vec<Lane>>,
    pub tasks: RwSignal<Vec<Task>>,
    pub labels: RwSignal<Vec<Label>>,
    pub modules: RwSignal<Vec<Module>>,
    pub selected: RwSignal<Option<String>>,
    pub layout: RwSignal<Layout>,
    pub filter: RwSignal<String>,
    pub message: RwSignal<Option<String>>,
    pub searching: RwSignal<bool>,
    pub dragging: RwSignal<Option<String>>,
    /// Bumped after every reload, so open views (History) fetch again.
    pub revision: RwSignal<u64>,
    data_version: RwSignal<Option<i64>>,
}

impl State {
    fn new() -> Self {
        Self {
            me: RwSignal::new(None),
            projects: RwSignal::new(Vec::new()),
            project_id: RwSignal::new(None),
            lanes: RwSignal::new(Vec::new()),
            tasks: RwSignal::new(Vec::new()),
            labels: RwSignal::new(Vec::new()),
            modules: RwSignal::new(Vec::new()),
            selected: RwSignal::new(None),
            layout: RwSignal::new(Layout::Board),
            filter: RwSignal::new(String::new()),
            message: RwSignal::new(None),
            searching: RwSignal::new(false),
            dragging: RwSignal::new(None),
            revision: RwSignal::new(0),
            data_version: RwSignal::new(None),
        }
    }

    pub fn project(&self) -> Option<Project> {
        let id = self.project_id.get()?;
        self.projects.with(|projects| projects.iter().find(|project| project.id == id).cloned())
    }

    pub fn project_key(&self, project_id: &str) -> String {
        self.projects.with_untracked(|projects| {
            projects
                .iter()
                .find(|project| project.id == project_id)
                .map(|project| project.key.clone())
                .unwrap_or_default()
        })
    }

    pub fn is_admin(&self) -> bool {
        self.me.with(|me| me.as_ref().is_some_and(|me| me.role == Role::Admin))
    }

    pub fn report(&self, error: ApiError) {
        self.message.set(Some(error.message));
        let message = self.message;
        set_timeout(move || message.set(None), Duration::from_secs(6));
    }

    /// Opens a project: its board, its key in the address, nothing selected.
    pub fn open_project(&self, project_id: String) {
        if let Some(key) = self.projects.with_untracked(|projects| {
            projects.iter().find(|project| project.id == project_id).map(|project| project.key.clone())
        }) && let Some(window) = web_sys::window()
        {
            let _ = window.location().set_hash(&key);
        }
        if self.project_id.get_untracked().as_deref() != Some(project_id.as_str()) {
            self.selected.set(None);
            self.filter.set(String::new());
            self.project_id.set(Some(project_id));
        }
        self.reload_board();
    }

    pub fn reload_projects(&self) {
        let state = *self;
        spawn_local(async move {
            match api::call::<Vec<Project>>("projects", json!({ "include_archived": false })).await {
                Ok(projects) => {
                    let current = state.project_id.get_untracked();
                    let hashed = web_sys::window()
                        .and_then(|window| window.location().hash().ok())
                        .map(|hash| hash.trim_start_matches('#').to_uppercase());
                    let still_there = current.filter(|id| projects.iter().any(|project| &project.id == id));
                    let from_address = hashed
                        .and_then(|key| projects.iter().find(|project| project.key == key))
                        .map(|project| project.id.clone());
                    let first = projects.first().map(|project| project.id.clone());
                    replace(state.projects, projects);
                    match still_there.or(from_address).or(first) {
                        Some(id) => state.open_project(id),
                        None => state.project_id.set(None),
                    }
                }
                Err(error) => state.report(error),
            }
        });
    }

    pub fn reload_board(&self) {
        let state = *self;
        let Some(project_id) = self.project_id.get_untracked() else { return };
        spawn_local(async move {
            let arguments = json!({ "project_id": project_id });
            let loaded = async {
                Ok::<_, ApiError>((
                    api::call::<Vec<Lane>>("lanes", arguments.clone()).await?,
                    api::call::<Vec<Task>>("tasks", arguments.clone()).await?,
                    api::call::<Vec<Label>>("labels", arguments.clone()).await?,
                    api::call::<Vec<Module>>("modules", arguments).await?,
                ))
            };
            match loaded.await {
                Ok((lanes, tasks, labels, modules)) => {
                    if state.project_id.get_untracked().as_deref() != Some(project_id.as_str()) {
                        return;
                    }
                    replace(state.lanes, lanes);
                    replace(state.tasks, tasks);
                    replace(state.labels, labels);
                    replace(state.modules, modules);
                    state.revision.update(|revision| *revision += 1);
                }
                Err(error) => state.report(error),
            }
        });
    }

    /// Runs a change, then reloads the board; `done` gets the answer when it worked.
    pub fn change<F>(&self, method: &'static str, arguments: Value, done: F)
    where
        F: FnOnce(Value) + 'static,
    {
        let state = *self;
        spawn_local(async move {
            match api::call::<Value>(method, arguments).await {
                Ok(answer) => {
                    done(answer);
                    state.reload_board();
                }
                Err(error) => state.report(error),
            }
        });
    }

    /// Reloads when another connection wrote to the store.
    fn poll(&self) {
        let state = *self;
        spawn_local(async move {
            let Ok(version) = api::call::<i64>("data_version", json!({})).await else { return };
            let previous = state.data_version.get_untracked();
            state.data_version.set(Some(version));
            if previous.is_some_and(|previous| previous != version) {
                state.reload_projects();
            }
        });
    }
}

/// Sets `signal` only when the value changed, so views showing it don't redraw (and lose focus or a
/// drag) on a reload that found nothing new.
fn replace<T: PartialEq + Send + Sync + 'static>(signal: RwSignal<T>, value: T) {
    if signal.with_untracked(|current| current != &value) {
        signal.set(value);
    }
}

#[component]
pub fn App() -> impl IntoView {
    let state = State::new();
    provide_context(state);

    spawn_local(async move {
        match api::me().await {
            Ok(me) => {
                state.me.set(Some(me));
                state.reload_projects();
                set_interval(move || state.poll(), POLL_INTERVAL);
            }
            Err(error) => state.report(error),
        }
    });

    let _keys = window_event_listener(ev::keydown, move |event| {
        let command = event.ctrl_key() || event.meta_key();
        if command && event.key().eq_ignore_ascii_case("k") {
            event.prevent_default();
            state.searching.set(true);
        } else if event.key() == "Escape" {
            if state.searching.get_untracked() {
                state.searching.set(false);
            } else {
                state.selected.set(None);
            }
        }
    });

    view! {
        <div class="shell">
            <Sidebar />
            <main class="page">
                <PageHeader />
                {move || match (state.me.get().is_some(), state.project_id.get().is_some()) {
                    (false, _) => view! { <p class="empty">"Loading…"</p> }.into_any(),
                    (true, false) => view! { <NoProjects /> }.into_any(),
                    (true, true) => match state.layout.get() {
                        Layout::Board => view! { <board::Board /> }.into_any(),
                        Layout::List => view! { <board::List /> }.into_any(),
                    },
                }}
            </main>
            <Show when=move || state.selected.get().is_some()>
                <panel::TaskPanel />
            </Show>
            <Show when=move || state.searching.get()>
                <search::SearchPalette />
            </Show>
            {move || state.message.get().map(|message| view! {
                <div class="toast" role="alert">
                    <span>{message}</span>
                    <button class="icon" aria-label="Dismiss" on:click=move |_| state.message.set(None)>"×"</button>
                </div>
            })}
        </div>
    }
}

#[component]
fn Sidebar() -> impl IntoView {
    let state = expect_context::<State>();
    let adding = RwSignal::new(false);
    let create = move |name: String| {
        adding.set(false);
        if name.trim().is_empty() {
            return;
        }
        let state = state;
        state.change("create_project", json!({ "name": name }), move |project| {
            if let Some(id) = project["id"].as_str() {
                state.project_id.set(Some(id.to_string()));
            }
            state.reload_projects();
        });
    };
    view! {
        <aside class="sidebar">
            <div class="brand">"OpenBoard"</div>
            <nav class="projects" aria-label="Projects">
                <For
                    each=move || state.projects.get()
                    key=|project| (project.id.clone(), project.name.clone(), project.key.clone(), project.color.clone())
                    let:project
                >
                    {
                        let id = project.id.clone();
                        let selected = id.clone();
                        view! {
                            <button
                                class="project"
                                class:selected=move || state.project_id.get().as_deref() == Some(selected.as_str())
                                on:click=move |_| state.open_project(id.clone())
                            >
                                <span class=format!("dot color-{}", project.color)></span>
                                <span class="project-name">{project.name.clone()}</span>
                                <span class="project-key">{project.key.clone()}</span>
                            </button>
                        }
                    }
                </For>
            </nav>
            <Show when=move || state.is_admin()>
                {move || if adding.get() {
                    view! {
                        <input
                            class="new-project"
                            placeholder="Project name"
                            autofocus
                            on:keydown=move |event| match event.key().as_str() {
                                "Enter" => create(event_target_value(&event)),
                                "Escape" => adding.set(false),
                                _ => {}
                            }
                            on:blur=move |_| adding.set(false)
                        />
                    }.into_any()
                } else {
                    view! { <button class="button subtle" on:click=move |_| adding.set(true)>"+ New project"</button> }.into_any()
                }}
            </Show>
            <div class="whoami">
                {move || state.me.get().map(|me| format!("{} · {}", me.name, if me.role == Role::Admin { "admin" } else { "member" }))}
            </div>
        </aside>
    }
}

#[component]
fn PageHeader() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <header class="page-header">
            <h1>{move || state.project().map(|project| project.name).unwrap_or_default()}</h1>
            <div class="tools">
                <input
                    class="filter"
                    type="search"
                    placeholder="Filter"
                    aria-label="Filter work items"
                    prop:value=move || state.filter.get()
                    on:input=move |event| state.filter.set(event_target_value(&event))
                />
                <div class="segmented" role="tablist">
                    <button
                        role="tab"
                        class:active=move || state.layout.get() == Layout::Board
                        on:click=move |_| state.layout.set(Layout::Board)
                    >"Board"</button>
                    <button
                        role="tab"
                        class:active=move || state.layout.get() == Layout::List
                        on:click=move |_| state.layout.set(Layout::List)
                    >"List"</button>
                </div>
                <button class="button" title="Search all projects (Ctrl K)" on:click=move |_| state.searching.set(true)>
                    "Search"<kbd>"Ctrl K"</kbd>
                </button>
            </div>
        </header>
    }
}

#[component]
fn NoProjects() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <div class="empty">
            <h2>"No projects yet"</h2>
            <p>{move || if state.is_admin() {
                "Create the first one with “+ New project” in the sidebar."
            } else {
                "Ask an admin to create a project for the team."
            }}</p>
        </div>
    }
}
