//! 🖼️ The views. State lives in [`State`], a set of signals every view reads from context; each
//! change goes to the server and the board reloads from it, so the server stays the one truth.

mod board;
mod board_menus;
mod menu;
mod panel;
mod people;
mod search;

use std::collections::HashMap;
use std::time::Duration;

use leptos::ev;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};

use crate::api::{self, ApiError};
use crate::cues;
use crate::model::{Label, Lane, Me, Module, Project, Role, Task, Teammate};

/// How often the page asks whether someone else changed the board.
const POLL_INTERVAL: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Board,
    List,
}

/// What the page area shows. The address keeps it: `#me`, `#team`, or a project key.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Project,
    MyWork,
    Team,
}

impl Page {
    fn hash(self) -> Option<&'static str> {
        match self {
            Page::Project => None,
            Page::MyWork => Some("me"),
            Page::Team => Some("team"),
        }
    }
}

fn set_address(hash: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_hash(hash);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuKind {
    /// A lane's menu, by lane id.
    Lane(String),
    /// A card's or row's menu, by task id.
    Card(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpenMenu {
    pub kind: MenuKind,
    pub anchor: crate::menu::Anchor,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    DeleteLane(String),
    DeleteTask(String),
}

#[derive(Clone, Copy)]
pub struct State {
    pub me: RwSignal<Option<Me>>,
    pub team: RwSignal<Vec<Teammate>>,
    pub page: RwSignal<Page>,
    /// Open items in every project, for My work and Team.
    pub all_tasks: RwSignal<Vec<Task>>,
    pub all_labels: RwSignal<Vec<Label>>,
    /// When each loaded task last changed (ms since 1970), from `task_activity`, by task id.
    pub activity: RwSignal<HashMap<String, i64>>,
    pub only_mine: RwSignal<bool>,
    /// The project key from the address when the page opened, used once projects arrive.
    wanted_key: RwSignal<Option<String>>,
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
    /// The one open popup menu.
    pub menu: RwSignal<Option<OpenMenu>>,
    /// The one open confirm dialog.
    pub dialog: RwSignal<Option<Dialog>>,
    /// The lane whose name field is open.
    pub renaming_lane: RwSignal<Option<String>>,
    pub dragging: RwSignal<Option<String>>,
    /// Where the dragged card would land; `None` when nowhere new.
    pub drop_target: RwSignal<Option<crate::board::Target>>,
    /// On the Team page, the card a dragged row would be dropped on: a teammate's name, or empty for
    /// Unassigned.
    pub drop_person: RwSignal<Option<String>>,
    /// The dragged card's height, for the gap that opens for it.
    pub drag_height: RwSignal<f64>,
    /// Where the pointer took hold of the dragged card, from its top left corner.
    pub grab: RwSignal<(f64, f64)>,
    /// Until this time (milliseconds since 1970) cards are gliding into place, so the board doesn't
    /// redraw under them.
    pub settle_until: RwSignal<f64>,
    /// Bumped after every reload, so open views (History) fetch again.
    pub revision: RwSignal<u64>,
    data_version: RwSignal<Option<i64>>,
}

impl State {
    fn new() -> Self {
        Self {
            me: RwSignal::new(None),
            team: RwSignal::new(Vec::new()),
            page: RwSignal::new(Page::Project),
            all_tasks: RwSignal::new(Vec::new()),
            all_labels: RwSignal::new(Vec::new()),
            activity: RwSignal::new(HashMap::new()),
            only_mine: RwSignal::new(false),
            wanted_key: RwSignal::new(None),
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
            menu: RwSignal::new(None),
            dialog: RwSignal::new(None),
            renaming_lane: RwSignal::new(None),
            dragging: RwSignal::new(None),
            drop_target: RwSignal::new(None),
            drop_person: RwSignal::new(None),
            drag_height: RwSignal::new(0.0),
            grab: RwSignal::new((0.0, 0.0)),
            settle_until: RwSignal::new(0.0),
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

    pub fn my_name(&self) -> String {
        self.me.with(|me| me.as_ref().map(|me| me.name.clone()).unwrap_or_default())
    }

    /// Any task loaded, on the board or for My work and Team.
    pub fn find_task(&self, id: &str) -> Option<Task> {
        self.tasks
            .with(|tasks| tasks.iter().find(|task| task.data.id == id).cloned())
            .or_else(|| self.all_tasks.with(|tasks| tasks.iter().find(|task| task.data.id == id).cloned()))
    }

    /// A label from the board's project or any other.
    pub fn label(&self, id: &str) -> Option<Label> {
        self.labels
            .with_untracked(|labels| labels.iter().find(|label| label.id == id).cloned())
            .or_else(|| self.all_labels.with_untracked(|labels| labels.iter().find(|label| label.id == id).cloned()))
    }

    /// Adds one project's change times, keeping those loaded for other projects.
    fn merge_activity(&self, loaded: HashMap<String, i64>) {
        let mut merged = self.activity.get_untracked();
        merged.extend(loaded);
        replace(self.activity, merged);
    }

    pub fn is_admin(&self) -> bool {
        self.me.with(|me| me.as_ref().is_some_and(|me| me.role == Role::Admin))
    }

    pub fn report(&self, error: ApiError) {
        self.message.set(Some(error.message));
        let message = self.message;
        set_timeout(move || message.set(None), Duration::from_secs(6));
    }

    /// Shows `text` in the toast for about 2 seconds.
    pub fn notify(&self, text: String) {
        self.message.set(Some(text.clone()));
        let message = self.message;
        set_timeout(
            move || {
                if message.with_untracked(|current| current.as_ref() == Some(&text)) {
                    message.set(None);
                }
            },
            Duration::from_secs(2),
        );
    }

    /// Closes what belongs to the page being left.
    fn close_popups(&self) {
        self.menu.set(None);
        self.dialog.set(None);
        self.renaming_lane.set(None);
    }

    /// Opens a project's board, with its key in the address.
    pub fn open_project(&self, project_id: String) {
        self.close_popups();
        set_address(&self.project_key(&project_id));
        if self.page.get_untracked() != Page::Project {
            self.selected.set(None);
            self.page.set(Page::Project);
        }
        self.use_project(project_id);
    }

    /// Opens My work or Team.
    pub fn open_page(&self, page: Page) {
        self.close_popups();
        if let Some(hash) = page.hash() {
            set_address(hash);
        }
        self.selected.set(None);
        self.page.set(page);
        self.reload_all_tasks();
    }

    /// Makes `project_id` the project the board and the task panel read lanes, labels, and modules
    /// from, without changing the page.
    fn use_project(&self, project_id: String) {
        if self.project_id.get_untracked().as_deref() != Some(project_id.as_str()) {
            if self.page.get_untracked() == Page::Project {
                self.selected.set(None);
            }
            self.filter.set(String::new());
            // A name field left over from the other project would hold this reload back.
            self.renaming_lane.set(None);
            self.project_id.set(Some(project_id));
        }
        self.reload_board();
    }

    /// Opens a task in the panel, from any page.
    pub fn select_task(&self, task: &Task) {
        if self.project_id.get_untracked().as_deref() != Some(task.data.project_id.as_str()) {
            self.use_project(task.data.project_id.clone());
        }
        self.selected.set(Some(task.data.id.clone()));
    }

    /// Reads the page and project from the address, once, when the page opens.
    fn read_address(&self) {
        let hash = web_sys::window().and_then(|window| window.location().hash().ok()).unwrap_or_default();
        match hash.trim_start_matches('#') {
            "me" => self.page.set(Page::MyWork),
            "team" => self.page.set(Page::Team),
            "" => {}
            key => self.wanted_key.set(Some(key.to_uppercase())),
        }
    }

    pub fn reload_projects(&self) {
        let state = *self;
        spawn_local(async move {
            match api::call::<Vec<Project>>("projects", json!({ "include_archived": false })).await {
                Ok(projects) => {
                    let current = state.project_id.get_untracked();
                    let still_there = current.filter(|id| projects.iter().any(|project| &project.id == id));
                    let from_address = state
                        .wanted_key
                        .get_untracked()
                        .and_then(|key| projects.iter().find(|project| project.key == key))
                        .map(|project| project.id.clone());
                    state.wanted_key.set(None);
                    let first = projects.first().map(|project| project.id.clone());
                    replace(state.projects, projects);
                    match still_there.or(from_address).or(first) {
                        Some(id) => state.use_project(id),
                        None => state.project_id.set(None),
                    }
                    if state.page.get_untracked() != Page::Project {
                        state.reload_all_tasks();
                    }
                }
                Err(error) => state.report(error),
            }
        });
    }

    pub fn reload_board(&self) {
        let state = *self;
        let Some(project_id) = self.project_id.get_untracked() else { return };
        // A redraw would drop a drag in progress, cut a glide short, or lose a lane name being
        // typed, so the reload waits.
        let wait = self.settle_until.get_untracked() - js_sys::Date::now();
        if self.dragging.get_untracked().is_some() || self.renaming_lane.get_untracked().is_some() || wait > 0.0 {
            set_timeout(move || state.reload_board(), Duration::from_millis(wait.max(200.0) as u64));
            return;
        }
        spawn_local(async move {
            let arguments = json!({ "project_id": project_id });
            let loaded = async {
                Ok::<_, ApiError>((
                    api::call::<Vec<Lane>>("lanes", arguments.clone()).await?,
                    api::call::<Vec<Task>>("tasks", arguments.clone()).await?,
                    api::call::<Vec<Label>>("labels", arguments.clone()).await?,
                    api::call::<Vec<Module>>("modules", arguments.clone()).await?,
                    api::call::<HashMap<String, i64>>("task_activity", arguments).await?,
                ))
            };
            match loaded.await {
                Ok((lanes, tasks, labels, modules, activity)) => {
                    if state.project_id.get_untracked().as_deref() != Some(project_id.as_str()) {
                        return;
                    }
                    // The name field may have opened while this was loading.
                    if state.renaming_lane.get_untracked().is_some() {
                        state.reload_board();
                        return;
                    }
                    state.merge_activity(activity);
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

    /// Loads every project's tasks and labels, for My work and Team.
    pub fn reload_all_tasks(&self) {
        let state = *self;
        // A redraw would drop a drag in progress on the Team page, so the reload waits.
        if self.dragging.get_untracked().is_some() {
            set_timeout(move || state.reload_all_tasks(), Duration::from_millis(200));
            return;
        }
        let project_ids: Vec<String> =
            self.projects.with_untracked(|projects| projects.iter().map(|project| project.id.clone()).collect());
        spawn_local(async move {
            let loaded = async {
                let mut tasks = Vec::new();
                let mut labels = Vec::new();
                let mut activity = HashMap::new();
                for project_id in project_ids {
                    let arguments = json!({ "project_id": project_id });
                    tasks.extend(api::call::<Vec<Task>>("tasks", arguments.clone()).await?);
                    labels.extend(api::call::<Vec<Label>>("labels", arguments.clone()).await?);
                    activity.extend(api::call::<HashMap<String, i64>>("task_activity", arguments).await?);
                }
                Ok::<_, ApiError>((tasks, labels, activity))
            };
            match loaded.await {
                Ok((tasks, labels, activity)) => {
                    state.merge_activity(activity);
                    replace(state.all_labels, labels);
                    replace(state.all_tasks, tasks);
                    state.revision.update(|revision| *revision += 1);
                }
                Err(error) => state.report(error),
            }
        });
    }

    /// Reloads what the open page shows.
    fn refresh(&self) {
        self.reload_board();
        if self.page.get_untracked() != Page::Project {
            self.reload_all_tasks();
        }
    }

    /// Runs a change, then reloads what the page shows; `done` gets the answer when it worked.
    pub fn change<F>(&self, method: &'static str, arguments: Value, done: F)
    where
        F: FnOnce(Value) + 'static,
    {
        let state = *self;
        spawn_local(async move {
            match api::call::<Value>(method, arguments).await {
                Ok(answer) => {
                    done(answer);
                    state.refresh();
                }
                Err(error) => {
                    state.report(error);
                    // A change the page already showed (a moved card or row) goes back.
                    state.refresh();
                }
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

/// Today's date in the browser's local time zone, `YYYY-MM-DD`.
pub fn today() -> String {
    let now = js_sys::Date::new_0();
    cues::ymd(now.get_full_year(), now.get_month() + 1, now.get_date())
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

    state.read_address();
    spawn_local(async move {
        let loaded = async { Ok::<_, ApiError>((api::me().await?, api::team().await?)) };
        match loaded.await {
            Ok((me, team)) => {
                state.me.set(Some(me));
                state.team.set(team);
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
            state.menu.set(None);
            state.searching.set(true);
        } else if event.key() == "Escape" {
            if state.menu.get_untracked().is_some() {
                board_menus::close_menu(state, true);
            } else if state.dialog.get_untracked().is_some() {
                state.dialog.set(None);
            } else if state.searching.get_untracked() {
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
                {move || match (state.me.get().is_some(), state.page.get(), state.project_id.get().is_some()) {
                    (false, _, _) => view! { <p class="empty">"Loading…"</p> }.into_any(),
                    (true, Page::MyWork, _) => view! { <people::MyWork /> }.into_any(),
                    (true, Page::Team, _) => view! { <people::TeamPage /> }.into_any(),
                    (true, Page::Project, false) => view! { <NoProjects /> }.into_any(),
                    (true, Page::Project, true) => match state.layout.get() {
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
            <board_menus::MenuHost />
            <board_menus::DialogHost />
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
            state.reload_projects();
            if let Some(id) = project["id"].as_str() {
                state.page.set(Page::Project);
                state.project_id.set(Some(id.to_string()));
            }
        });
    };
    view! {
        <aside class="sidebar">
            <div class="brand">"OpenBoard"</div>
            <nav class="views" aria-label="People">
                <button class="project" class:selected=move || state.page.get() == Page::MyWork on:click=move |_| state.open_page(Page::MyWork)>
                    <span class="view-icon" aria-hidden="true">"◉"</span>
                    <span class="project-name">"My work"</span>
                </button>
                <button class="project" class:selected=move || state.page.get() == Page::Team on:click=move |_| state.open_page(Page::Team)>
                    <span class="view-icon" aria-hidden="true">"◎"</span>
                    <span class="project-name">"Team"</span>
                </button>
            </nav>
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
                                class:selected=move || state.page.get() == Page::Project && state.project_id.get().as_deref() == Some(selected.as_str())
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
            <h1>{move || match state.page.get() {
                Page::Project => state.project().map(|project| project.name).unwrap_or_default(),
                Page::MyWork => "My work".to_string(),
                Page::Team => "Team".to_string(),
            }}</h1>
            <div class="tools">
                <Show when=move || state.page.get() == Page::Project>
                <input
                    class="filter"
                    type="search"
                    placeholder="Filter"
                    aria-label="Filter work items"
                    prop:value=move || state.filter.get()
                    on:input=move |event| state.filter.set(event_target_value(&event))
                />
                <button
                    class="button"
                    class:primary=move || state.only_mine.get()
                    aria-pressed=move || state.only_mine.get().to_string()
                    title="Show only items assigned to you"
                    on:click=move |_| state.only_mine.update(|only| *only = !*only)
                >"Mine"</button>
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
                </Show>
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
