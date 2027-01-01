//! 🖼️ The views. State lives in [`State`], a set of signals every view reads from context; each
//! change goes to the server and the board reloads from it, so the server stays the one truth.

mod board;
mod board_menus;
mod home;
mod keys;
mod lens;
mod liquid;
mod menu;
mod new_item;
mod org;
mod panel;
mod people;
mod planning;
mod search;
mod sidebar;
mod sort;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use leptos::ev;
use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use wasm_bindgen::{JsCast, JsValue};

use sort::{SortControl, SortHint};

pub use crate::address::Tab;
use crate::address::{self, Address, OrgTab};
use crate::api::{self, ApiError};
use crate::appearance::{Appearance, SCHEME_KEY, SURFACE_KEY, Scheme, Surface, html_class};
use crate::cues;
use crate::devices::DeviceType;
use crate::display::{DISPLAY_KEY, Display};
use crate::filters::{self, Filters};
use crate::level::{Feature, Level, View};
use crate::model::{Label, Lane, Me, Module, Pin, Project, ProjectPerson, Role, Task, Teammate};
use crate::reminders;
use crate::shortcuts::{self, Press, SIDEBAR_KEY, Sequence, Situation};
use crate::sort::Sort;
use crate::spaces::{self, Direction, Scope};
use crate::spring;
use crate::team_view::{self, DonePeriod, TeamView};
use crate::theme::{self, SpaceTheme, ThemeDraft};

/// How often the page asks whether someone else changed the board.
const POLL_INTERVAL: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Board,
    List,
}

/// What the page area shows. The address keeps it: no fragment for Home, `#me`, `#team`, `#org`, or
/// a project key and tab.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Project,
    MyWork,
    Team,
    /// Who is on each project. In the sidebar for admins; members reach it by address, read-only.
    Organization,
}

impl Page {
    fn hash(self) -> Option<&'static str> {
        match self {
            Page::Home => Some(""),
            Page::Project => None,
            Page::MyWork => Some("me"),
            Page::Team => Some("team"),
            Page::Organization => Some("org"),
        }
    }
}

fn set_address(hash: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_hash(hash);
    }
}

/// Removes the fragment with `history.pushState`, when the location has one. No `hashchange` fires.
fn clear_address() {
    let Some(window) = web_sys::window() else { return };
    let location = window.location();
    if location.hash().unwrap_or_default().is_empty() {
        return;
    }
    if let (Ok(path), Ok(search), Ok(history)) = (location.pathname(), location.search(), window.history()) {
        let _ = history.push_state_with_url(&JsValue::NULL, "", Some(&format!("{path}{search}")));
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuKind {
    /// A lane's menu, by lane id.
    Lane(String),
    /// A card's or row's menu, by task id.
    Card(String),
    /// The sidebar's project menu, by project id.
    Project(String),
    /// A pinned row's menu, by pin id.
    Pin(String),
    /// The sidebar footer's Appearance menu.
    Appearance,
    /// The header's Filters menu.
    Filters,
    /// The header's Display menu.
    Display,
    /// The header's Sort menu.
    Sort,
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
    /// New (None) or edit (Some(module id)).
    ModuleEditor(Option<String>),
    DeleteModule(String),
    /// An archived task, which isn't in `state.tasks`, so its title travels with it.
    DeleteArchived {
        id: String,
        title: String,
    },
    /// A project's settings, by project id.
    ProjectSettings(String),
    /// A project's theme editor, by project id.
    ThemeEditor(String),
    /// The New Work Item form; Some when it makes an item linked to another one.
    NewWorkItem(Option<crate::draft::Link>),
    /// The list of keyboard shortcuts.
    Shortcuts,
    /// Rename someone on the team, by their current name (admins, from the Organization page).
    RenamePerson(String),
    /// What this person's view shows; `raised` when it opened because their level went up.
    YourView {
        raised: bool,
    },
    /// Clear an item's reminder from the Organization table: the item's id, and its key and title.
    ClearReminder {
        task_id: String,
        name: String,
    },
}

/// The Team page's items and the period its done items were loaded for.
#[derive(Clone, PartialEq)]
pub struct TeamTasks {
    pub period: DonePeriod,
    pub tasks: Vec<Task>,
}

#[derive(Clone, Copy)]
pub struct State {
    pub me: RwSignal<Option<Me>>,
    pub team: RwSignal<Vec<Teammate>>,
    /// Who is on each project (`project_people`), loaded with the projects.
    pub people: RwSignal<Vec<ProjectPerson>>,
    pub page: RwSignal<Page>,
    /// The Organization tab shown while the page is Organization (admins see the tab list).
    pub org_tab: RwSignal<OrgTab>,
    /// The project tab shown while the page is a project, and returned to from My work and Team.
    pub tab: RwSignal<Tab>,
    /// Every project's items, for Home and My work.
    pub all_tasks: RwSignal<Vec<Task>>,
    /// The Team page's items; None until first loaded.
    pub team_tasks: RwSignal<Option<TeamTasks>>,
    /// This person's choices on the Team page, as this browser last kept them.
    pub team_view: RwSignal<TeamView>,
    /// The period whose load last failed, so the page stops saying it is busy.
    team_failed: RwSignal<Option<DonePeriod>>,
    pub all_labels: RwSignal<Vec<Label>>,
    /// When each loaded task last changed (ms since 1970), from `task_activity`, by task id.
    pub activity: RwSignal<HashMap<String, i64>>,
    /// When loaded tasks arrived in their project in the last day, and who brought them, by task id.
    pub arrivals: RwSignal<HashMap<String, cues::Arrival>>,
    /// When loaded tasks were given to their assignee in the last day, and by whom, by task id.
    pub assignments: RwSignal<HashMap<String, cues::Assignment>>,
    /// Open items held up by an open item that blocks them (`blocked_task_ids`), every project's.
    pub blocked: RwSignal<HashSet<String>>,
    /// Every reminder (`reminders`), fired or not, for cards, the panel and Home.
    pub reminders: RwSignal<Vec<reminders::Reminder>>,
    /// The minute (ms since 1970, whole minutes), so new-item highlights fade as time passes.
    pub minute: RwSignal<i64>,
    pub only_mine: RwSignal<bool>,
    /// The project key from the address when the page opened, used once projects arrive.
    wanted_key: RwSignal<Option<String>>,
    pub projects: RwSignal<Vec<Project>>,
    pub project_id: RwSignal<Option<String>>,
    pub lanes: RwSignal<Vec<Lane>>,
    /// The project `lanes`, `labels` and `modules` were last loaded for.
    lanes_of: RwSignal<Option<String>>,
    /// Each project's board as last fetched, by project id, so a switch draws at once.
    board_cache: StoredValue<HashMap<String, BoardData>>,
    /// Goes up whenever the kept boards are forgotten, so a fetch begun before can't put one back.
    board_generation: StoredValue<u64>,
    /// Whether `prefetch_boards` is running.
    prefetching: StoredValue<bool>,
    pub tasks: RwSignal<Vec<Task>>,
    pub labels: RwSignal<Vec<Label>>,
    pub modules: RwSignal<Vec<Module>>,
    pub pins: RwSignal<Vec<Pin>>,
    /// The module or label the board and list are narrowed to.
    pub scope: RwSignal<Option<Scope>>,
    /// What the current project's board and list are filtered by.
    pub filters: RwSignal<Filters>,
    /// What cards show and how the board is laid out, as this browser last chose.
    pub display: RwSignal<Display>,
    /// The order of the cards, as this browser last chose.
    pub sort: RwSignal<Sort>,
    /// Some while the hint about sorted dragging shows; the number tells showings apart.
    pub sort_hint: RwSignal<Option<u64>>,
    /// The theme editor's live preview: (project id, draft). None when the editor is closed.
    pub theme_draft: RwSignal<Option<(String, ThemeDraft)>>,
    /// Each project's stored filters, so they last the visit even when sessionStorage fails.
    session_filters: StoredValue<HashMap<String, String>>,
    /// Whether the All projects list is open.
    pub project_list: RwSignal<bool>,
    /// Whether the project's name field is open.
    pub renaming_project: RwSignal<bool>,
    /// Whether the new project's name field is open.
    pub adding_project: RwSignal<bool>,
    /// Set only by a project switch: which way to slide, and a count that tells switches apart.
    pub slide: RwSignal<Option<(Direction, u64)>>,
    /// A pin or project being dragged.
    reordering: RwSignal<Option<sidebar::Reorder>>,
    pub selected: RwSignal<Option<String>>,
    pub layout: RwSignal<Layout>,
    pub filter: RwSignal<String>,
    pub message: RwSignal<Option<String>>,
    pub searching: RwSignal<bool>,
    /// Glass or solid, light or dark, as this browser last chose.
    pub appearance: RwSignal<Appearance>,
    /// The one open popup menu.
    pub menu: RwSignal<Option<OpenMenu>>,
    /// The one open confirm dialog.
    pub dialog: RwSignal<Option<Dialog>>,
    /// The lane whose name field is open.
    pub renaming_lane: RwSignal<Option<String>>,
    /// Whether the sidebar is hidden, as this browser last chose.
    pub sidebar_hidden: RwSignal<bool>,
    /// Bumped to rename the open item, so the panel shows the tab with its Title.
    rename_asked: RwSignal<u64>,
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
    /// This person's level, as the page opened: a raise shows on the next visit, never mid-task.
    pub level: RwSignal<Level>,
    /// An admin's "Preview as": the page as someone at that level sees it, power tools off.
    pub preview: RwSignal<Option<Level>>,
    /// Power tools, as this browser last chose; None until chosen (on for admins, off for others).
    pub power_tools: RwSignal<Option<bool>>,
}

impl State {
    fn new() -> Self {
        Self {
            me: RwSignal::new(None),
            team: RwSignal::new(Vec::new()),
            people: RwSignal::new(Vec::new()),
            page: RwSignal::new(Page::Home),
            org_tab: RwSignal::new(OrgTab::People),
            tab: RwSignal::new(Tab::Board),
            all_tasks: RwSignal::new(Vec::new()),
            team_tasks: RwSignal::new(None),
            team_view: RwSignal::new(TeamView::default()),
            team_failed: RwSignal::new(None),
            all_labels: RwSignal::new(Vec::new()),
            activity: RwSignal::new(HashMap::new()),
            arrivals: RwSignal::new(HashMap::new()),
            assignments: RwSignal::new(HashMap::new()),
            blocked: RwSignal::new(HashSet::new()),
            reminders: RwSignal::new(Vec::new()),
            minute: RwSignal::new(this_minute()),
            only_mine: RwSignal::new(false),
            wanted_key: RwSignal::new(None),
            projects: RwSignal::new(Vec::new()),
            project_id: RwSignal::new(None),
            lanes: RwSignal::new(Vec::new()),
            lanes_of: RwSignal::new(None),
            board_cache: StoredValue::new(HashMap::new()),
            board_generation: StoredValue::new(0),
            prefetching: StoredValue::new(false),
            tasks: RwSignal::new(Vec::new()),
            labels: RwSignal::new(Vec::new()),
            modules: RwSignal::new(Vec::new()),
            pins: RwSignal::new(Vec::new()),
            scope: RwSignal::new(None),
            filters: RwSignal::new(Filters::default()),
            display: RwSignal::new(stored_display()),
            sort: RwSignal::new(sort::stored_sort()),
            sort_hint: RwSignal::new(None),
            theme_draft: RwSignal::new(None),
            session_filters: StoredValue::new(HashMap::new()),
            project_list: RwSignal::new(false),
            renaming_project: RwSignal::new(false),
            adding_project: RwSignal::new(false),
            slide: RwSignal::new(None),
            reordering: RwSignal::new(None),
            selected: RwSignal::new(None),
            layout: RwSignal::new(Layout::Board),
            filter: RwSignal::new(String::new()),
            message: RwSignal::new(None),
            searching: RwSignal::new(false),
            appearance: RwSignal::new(stored_appearance()),
            menu: RwSignal::new(None),
            dialog: RwSignal::new(None),
            renaming_lane: RwSignal::new(None),
            sidebar_hidden: RwSignal::new(stored_sidebar_hidden()),
            level: RwSignal::new(Level::Basics),
            preview: RwSignal::new(None),
            power_tools: RwSignal::new(stored_power_tools()),
            rename_asked: RwSignal::new(0),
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

    /// The theme of the project the sidebar shows, or the one being edited for it.
    fn space_theme(&self) -> SpaceTheme {
        let Some(project) = self.project() else { return theme::neutral() };
        self.theme_draft.with(|draft| match draft {
            Some((id, draft)) if *id == project.id => draft.space_theme(&project.color),
            _ => theme::space_theme(&project),
        })
    }

    /// The filters and scope last used for a project in this session.
    fn stored_filters(&self, project_id: &str) -> (Filters, Option<Scope>) {
        let key = filters::storage_key(project_id);
        let text = self
            .session_filters
            .with_value(|stored| stored.get(&key).cloned())
            .or_else(|| session_storage().and_then(|storage| storage.get_item(&key).ok().flatten()));
        filters::from_stored(text.as_deref())
    }

    fn store_filters(&self, project_id: &str, text: String) {
        let key = filters::storage_key(project_id);
        if let Some(storage) = session_storage() {
            let _ = storage.set_item(&key, &text);
        }
        self.session_filters.update_value(|stored| {
            stored.insert(key, text);
        });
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

    /// The device name prefixes and types the server is set up with (tracked).
    pub fn device_types(&self) -> Vec<DeviceType> {
        self.me.with(|me| me.as_ref().map(|me| me.device_types.clone()).unwrap_or_default())
    }

    /// Any task loaded, on the board or for My work and Team.
    pub fn find_task(&self, id: &str) -> Option<Task> {
        let named = |tasks: &[Task]| tasks.iter().find(|task| task.data.id == id).cloned();
        self.tasks
            .with(|tasks| named(tasks))
            .or_else(|| {
                if self.page.get() != Page::Team {
                    return None;
                }
                self.team_tasks.with(|loaded| loaded.as_ref().and_then(|loaded| named(&loaded.tasks)))
            })
            .or_else(|| self.all_tasks.with(|tasks| named(tasks)))
    }

    /// Changes this person's Team page choices and keeps them in the browser.
    pub fn edit_team_view(&self, edit: impl FnOnce(&mut TeamView)) {
        let mut view = self.team_view.get_untracked();
        edit(&mut view);
        let name = self.me.with_untracked(|me| me.as_ref().map(|me| me.name.clone()));
        if let Some(name) = name {
            store_team_view(&name, &view);
        }
        replace(self.team_view, view);
    }

    /// Chooses how far back the Team page's Done sections look, and loads that much.
    pub fn choose_done_period(&self, period: DonePeriod) {
        self.team_failed.set(None);
        self.edit_team_view(|view| view.period = period);
        self.load_team_tasks();
    }

    /// Whether the chosen period is still on its way (tracked).
    pub fn team_busy(&self) -> bool {
        let chosen = self.team_view.with(|view| view.period);
        let stale = self.team_tasks.with(|loaded| loaded.as_ref().is_some_and(|loaded| loaded.period != chosen));
        stale && self.team_failed.get() != Some(chosen)
    }

    /// While a row is dragged, runs `then` a little later and says so: a redraw would drop the drag.
    fn wait_for_drag(&self, then: fn(&State)) -> bool {
        if self.dragging.get_untracked().is_none() {
            return false;
        }
        let state = *self;
        set_timeout(move || then(&state), Duration::from_millis(200));
        true
    }

    /// Loads the Team page's items for the chosen period, and nothing else.
    fn load_team_tasks(&self) {
        let state = *self;
        if self.wait_for_drag(State::load_team_tasks) {
            return;
        }
        if self.team_tasks.with_untracked(Option::is_none) {
            self.reload_all_tasks();
            return;
        }
        let period = self.team_view.with_untracked(|view| view.period);
        spawn_local(async move {
            match fetch_team_tasks(period).await {
                // A drag may have started while this was loading.
                Ok(_) if state.dragging.get_untracked().is_some() => state.load_team_tasks(),
                Ok(tasks) => state.take_team_tasks(period, tasks),
                Err(error) => {
                    state.team_failed.set(Some(period));
                    state.report(error);
                }
            }
        });
    }

    /// Puts loaded Team items on the page, unless another period has been chosen since.
    fn take_team_tasks(&self, period: DonePeriod, tasks: Vec<Task>) {
        if self.team_view.with_untracked(|view| view.period) != period {
            return;
        }
        self.team_failed.set(None);
        replace(self.team_tasks, Some(TeamTasks { period, tasks }));
    }

    /// When an admin renamed this person, moves the Team page choices to the new name.
    fn follow_rename(&self, name: &str) {
        let old = self.me.with_untracked(|me| me.as_ref().map(|me| me.name.clone()));
        let Some(old) = old.filter(|old| old != name) else { return };
        self.team_view.with_untracked(|view| store_team_view(name, view));
        if let Some(storage) = sidebar::storage() {
            let _ = storage.remove_item(&team_view::storage_key(&old));
        }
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

    /// Puts in what `task_arrivals` says about these tasks, and forgets what it no longer says about them.
    fn merge_arrivals(&self, task_ids: &[String], loaded: HashMap<String, cues::Arrival>) {
        let mut merged = self.arrivals.get_untracked();
        for id in task_ids {
            merged.remove(id);
        }
        merged.extend(loaded);
        replace(self.arrivals, merged);
    }

    /// Like `merge_arrivals`, for `task_assignments`.
    fn merge_assignments(&self, task_ids: &[String], loaded: HashMap<String, cues::Assignment>) {
        let mut merged = self.assignments.get_untracked();
        for id in task_ids {
            merged.remove(id);
        }
        merged.extend(loaded);
        replace(self.assignments, merged);
    }

    /// Like `merge_arrivals`, for `blocked_task_ids`.
    fn merge_blocked(&self, task_ids: &[String], loaded: Vec<String>) {
        let mut merged = self.blocked.get_untracked();
        for id in task_ids {
            merged.remove(id);
        }
        merged.extend(loaded);
        replace(self.blocked, merged);
    }

    /// Whether the lanes, tasks, labels and modules on hand are the current project's (tracked).
    pub fn board_loaded(&self) -> bool {
        self.project_id.with(|current| current.is_some() && self.lanes_of.with(|loaded| loaded == current))
    }

    pub fn is_admin(&self) -> bool {
        self.me.with(|me| me.as_ref().is_some_and(|me| me.role == Role::Admin))
    }

    /// Whether the Organization page shows its tab list (tracked): admins, not in Preview As.
    pub fn shows_org_tabs(&self) -> bool {
        self.is_admin() && self.preview.get().is_none()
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

    /// Opens the New Work Item dialog. Does nothing when there are no projects.
    pub fn open_new_work_item(&self) {
        if self.projects.with_untracked(Vec::is_empty) {
            return;
        }
        self.menu.set(None);
        replace(self.project_list, false);
        replace(self.searching, false);
        // A form already open keeps what was typed.
        replace(self.dialog, Some(Dialog::NewWorkItem(None)));
    }

    /// Opens the Ctrl K palette.
    fn open_search(&self) {
        self.menu.set(None);
        replace(self.project_list, false);
        self.searching.set(true);
        // A palette not yet drawn focuses itself.
        search::focus_input();
    }

    /// Sets and stores the sidebar choice. Hiding closes the All projects list, which is in it.
    /// What this page shows (`level.rs`).
    pub fn view(&self) -> View {
        if let Some(level) = self.preview.get() {
            return View { level, power_tools: false };
        }
        let admin = self.is_admin();
        View {
            level: if admin { Level::Everyday } else { self.level.get() },
            power_tools: self.power_tools.get().unwrap_or(admin),
        }
    }

    /// Whether this page shows `feature`, tracked.
    pub fn shows(&self, feature: Feature) -> bool {
        self.view().shows(feature)
    }

    pub fn shows_untracked(&self, feature: Feature) -> bool {
        untrack(|| self.shows(feature))
    }

    /// Display as this page applies it: the Display menu's choices with power tools, else the
    /// defaults; labels and modules only from Everyday.
    pub fn shown_display(&self) -> Display {
        let mut display = if self.shows(Feature::Display) { self.display.get() } else { Display::default() };
        if !self.shows(Feature::Details) {
            display.show_labels = false;
            display.show_module = false;
        }
        display
    }

    /// The sort as this page applies it: Manual order in a view without Sort.
    pub fn shown_sort(&self) -> Sort {
        if self.shows(Feature::Filters) { self.sort.get() } else { Sort::Manual }
    }

    /// The tab drawn: Board in place of one this view doesn't show.
    pub fn shown_tab(&self) -> Tab {
        match self.tab.get() {
            Tab::Overview | Tab::Modules | Tab::Labels if !self.shows(Feature::ProjectTabs) => Tab::Board,
            Tab::Archived if !self.shows(Feature::Archived) => Tab::Board,
            tab => tab,
        }
    }

    /// The layout drawn: Board unless this view has the Board/List switch.
    pub fn shown_layout(&self) -> Layout {
        if self.shows(Feature::Filters) { self.layout.get() } else { Layout::Board }
    }

    pub fn set_power_tools(&self, on: bool) {
        self.power_tools.set(Some(on));
        if let Some(storage) = sidebar::storage() {
            let _ = storage.set_item(POWER_TOOLS_KEY, if on { "on" } else { "off" });
        }
    }

    pub fn set_sidebar_hidden(&self, hidden: bool) {
        if hidden {
            replace(self.project_list, false);
        }
        replace(self.sidebar_hidden, hidden);
        if let Some(storage) = sidebar::storage() {
            let _ = storage.set_item(SIDEBAR_KEY, shortcuts::sidebar_to_stored(hidden));
        }
    }

    /// Shows the sidebar if hidden, closes any menu, and opens the All projects list.
    pub fn open_all_projects(&self) {
        if self.sidebar_hidden.get_untracked() {
            self.set_sidebar_hidden(false);
        }
        self.menu.set(None);
        replace(self.project_list, true);
    }

    /// Closes what belongs to the page being left.
    fn close_popups(&self) {
        self.menu.set(None);
        self.dialog.set(None);
        self.renaming_lane.set(None);
        replace(self.project_list, false);
        replace(self.renaming_project, false);
        replace(self.reordering, None);
    }

    /// The project ids as the space bar lists them.
    fn project_order(&self) -> Vec<String> {
        self.projects.with_untracked(|projects| projects.iter().map(|project| project.id.clone()).collect())
    }

    /// Opens project `id`, sliding towards it when it replaces another project's page.
    pub fn switch_project(&self, id: String) {
        let from = (self.page.get_untracked() == Page::Project).then(|| self.project_id.get_untracked()).flatten();
        let direction = spaces::slide_direction(&self.project_order(), from.as_deref(), &id);
        self.open_project(id);
        if let Some(direction) = direction {
            self.slide.update(|slide| {
                let generation = slide.map_or(0, |(_, generation)| generation) + 1;
                *slide = Some((direction, generation));
            });
        }
    }

    /// Switches to the previous or next project in bar order, wrapping.
    pub fn step_project(&self, direction: Direction) {
        let order = self.project_order();
        if order.len() < 2 {
            return;
        }
        if let Some(id) = spaces::neighbour(&order, self.project_id.get_untracked().as_deref(), direction) {
            self.switch_project(id);
        }
    }

    /// Narrows the board to a module or label (or not at all), and shows it.
    pub fn set_scope(&self, scope: Option<Scope>) {
        if self.page.get_untracked() != Page::Project || self.tab.get_untracked() != Tab::Board {
            let Some(id) = self.project_id.get_untracked() else { return };
            self.open_project_at(id, Tab::Board);
        }
        replace(self.scope, scope);
    }

    /// Shows a project that was just created, before the project list has it.
    fn open_new_project(&self, project: &Value) {
        let (Some(id), Some(key)) = (project["id"].as_str(), project["key"].as_str()) else { return };
        self.close_popups();
        let tab = self.tab.get_untracked().kept_on_switch();
        replace(self.tab, tab);
        set_address(&address::format(key, tab));
        self.selected.set(None);
        self.filter.set(String::new());
        self.scope.set(None);
        replace(self.filters, Filters::default());
        self.page.set(Page::Project);
        self.project_id.set(Some(id.to_string()));
        self.reload_projects();
    }

    /// Opens a project on the tab last used (Board in place of Archived).
    pub fn open_project(&self, project_id: String) {
        self.open_project_at(project_id, self.tab.get_untracked().kept_on_switch());
    }

    /// Opens a tab of the current project.
    pub fn open_tab(&self, tab: Tab) {
        if let Some(id) = self.project_id.get_untracked() {
            self.open_project_at(id, tab);
        }
    }

    /// Opens a project's tab, with both in the address.
    pub fn open_project_at(&self, project_id: String, tab: Tab) {
        self.close_popups();
        replace(self.tab, tab);
        set_address(&address::format(&self.project_key(&project_id), tab));
        if self.page.get_untracked() != Page::Project {
            self.selected.set(None);
            self.page.set(Page::Project);
        }
        self.use_project(project_id);
    }

    /// Opens Home, My work or Team.
    pub fn open_page(&self, page: Page) {
        self.close_popups();
        match page.hash() {
            // Home's address has no `#` at all.
            Some("") => clear_address(),
            Some(hash) => set_address(hash),
            None => {}
        }
        self.selected.set(None);
        if page == Page::Organization {
            // The sidebar and palette open People; only the address picks Reminders.
            self.org_tab.set(OrgTab::People);
        }
        self.page.set(page);
        self.reload_all_tasks();
    }

    /// Opens a tab of the Organization page, from any page, and puts it in the address.
    pub fn open_org_tab(&self, tab: OrgTab) {
        self.close_popups();
        let from_other_page = self.page.get_untracked() != Page::Organization;
        set_address(tab.hash());
        self.selected.set(None);
        self.org_tab.set(tab);
        self.page.set(Page::Organization);
        if from_other_page {
            self.reload_all_tasks();
        }
    }

    /// Makes `project_id` the project the board and the task panel read lanes, labels, and modules
    /// from, without changing the page.
    fn use_project(&self, project_id: String) {
        if self.project_id.get_untracked().as_deref() != Some(project_id.as_str()) {
            if self.page.get_untracked() == Page::Project {
                self.selected.set(None);
            }
            self.filter.set(String::new());
            let (filters, scope) = self.stored_filters(&project_id);
            replace(self.filters, filters);
            replace(self.scope, scope);
            replace(self.renaming_project, false);
            // A name field or drag left over from the other project would hold this reload back.
            self.renaming_lane.set(None);
            replace(self.reordering, None);
            self.project_id.set(Some(project_id.clone()));
            // A board kept from earlier shows at once; the reload below brings it up to date.
            if let Some(board) = self.board_cache.with_value(|cache| cache.get(&project_id).cloned()) {
                self.show_board(project_id, board);
            }
        }
        self.reload_board();
    }

    /// The project's lead, when they are on the team.
    pub fn lead_of(&self, project_id: &str) -> Option<String> {
        self.people.with(|people| self.team.with(|team| crate::org::lead(people, project_id, team)))
    }

    /// Sets who is on a project: its lead and members, as `org::with_place` gives them.
    pub fn set_project_people(&self, project_id: &str, (lead, members): (String, Vec<String>)) {
        let state = *self;
        let arguments = json!({ "project_id": project_id, "lead": lead, "members": members });
        self.change("set_project_people", arguments, move |_| state.reload_projects());
    }

    /// Opens a task in the panel, from any page.
    pub fn select_task(&self, task: &Task) {
        if self.project_id.get_untracked().as_deref() != Some(task.data.project_id.as_str()) {
            self.use_project(task.data.project_id.clone());
        }
        self.selected.set(Some(task.data.id.clone()));
    }

    /// Opens `task` in the panel as an item link does: on a project page, the page and address follow
    /// the item to its project, as from Ctrl K.
    pub fn show_task(&self, task: &Task) {
        let other = self.project_id.get_untracked().as_ref() != Some(&task.data.project_id);
        if self.page.get_untracked() == Page::Project && other {
            self.open_project(task.data.project_id.clone());
            self.selected.set(Some(task.data.id.clone()));
        } else {
            self.select_task(task);
        }
    }

    /// Opens the work item a note names (`WEB-12`, upper-cased) in the panel: from the loaded items
    /// when it is there, else found by search. An id that names no open item says so.
    pub fn open_reference(&self, shown_id: String) {
        let state = *self;
        let wanted = shown_id.clone();
        let named = move |task: &Task| task.display_id(&state.project_key(&task.data.project_id)) == wanted;
        let loaded = self
            .tasks
            .with_untracked(|tasks| tasks.iter().find(|task| named(task)).cloned())
            .or_else(|| self.all_tasks.with_untracked(|tasks| tasks.iter().find(|task| named(task)).cloned()));
        if let Some(task) = loaded {
            state.show_task(&task);
            return;
        }
        let query = shown_id.clone();
        spawn_local(async move {
            match api::call::<Vec<Task>>("search_tasks", json!({ "query": query, "limit": 20 })).await {
                Ok(found) => match found.iter().find(|task| named(task)) {
                    Some(task) => state.show_task(task),
                    None => state.notify(format!("{shown_id} isn't open. It may be archived or moved.")),
                },
                Err(error) => state.report(error),
            }
        });
    }

    /// Reads the page, project, and tab from the address, once, when the page opens.
    fn read_address(&self) {
        let hash = web_sys::window().and_then(|window| window.location().hash().ok()).unwrap_or_default();
        match address::parse(&hash) {
            Address::MyWork => self.page.set(Page::MyWork),
            Address::Team => self.page.set(Page::Team),
            Address::Organization => {
                self.org_tab.set(OrgTab::People);
                self.page.set(Page::Organization);
            }
            Address::OrganizationReminders => {
                self.org_tab.set(OrgTab::Reminders);
                self.page.set(Page::Organization);
            }
            Address::Home => self.page.set(Page::Home),
            Address::Project { key, tab } => {
                self.page.set(Page::Project);
                self.wanted_key.set(Some(key));
                self.tab.set(tab);
            }
        }
    }

    /// Follows the address when it changes with the page open (Back, Forward, a typed or linked
    /// `#KEY`), so the page always shows what the address says.
    fn follow_address(&self) {
        let hash = web_sys::window().and_then(|window| window.location().hash().ok()).unwrap_or_default();
        match address::parse(&hash) {
            Address::MyWork if self.page.get_untracked() != Page::MyWork => self.open_page(Page::MyWork),
            Address::Team if self.page.get_untracked() != Page::Team => self.open_page(Page::Team),
            Address::Organization => self.follow_org_tab(OrgTab::People),
            Address::OrganizationReminders => self.follow_org_tab(OrgTab::Reminders),
            Address::Home if self.page.get_untracked() != Page::Home => self.open_page(Page::Home),
            Address::MyWork | Address::Team | Address::Home => {}
            Address::Project { key, tab } => {
                let found = self.projects.with_untracked(|projects| {
                    projects.iter().find(|project| project.key == key).map(|project| project.id.clone())
                });
                let showing = self.page.get_untracked() == Page::Project
                    && self.project_id.get_untracked() == found
                    && self.tab.get_untracked() == tab;
                match found {
                    Some(id) if !showing => self.open_project_at(id, tab),
                    Some(_) => {}
                    None => self.unknown_key(&key),
                }
            }
        }
    }

    /// The address names an Organization tab: show it when the page or the tab differs.
    fn follow_org_tab(&self, tab: OrgTab) {
        if self.page.get_untracked() != Page::Organization || self.org_tab.get_untracked() != tab {
            self.open_org_tab(tab);
        }
    }

    /// An address names a project key nobody has (an old bookmark, or a key an admin changed):
    /// say so, and put the address of what the page shows in its place, adding no history entry.
    fn unknown_key(&self, key: &str) {
        self.message.set(Some(format!("No project has the key {key}.")));
        let Some(window) = web_sys::window() else { return };
        let location = window.location();
        let (Ok(path), Ok(search), Ok(history)) = (location.pathname(), location.search(), window.history()) else {
            return;
        };
        let hash = match self.page.get_untracked().hash() {
            Some("org") => self.org_tab.get_untracked().hash().to_string(),
            Some(page) => page.to_string(),
            None => match self.project_id.get_untracked() {
                Some(id) => address::format(&self.project_key(&id), self.tab.get_untracked()),
                None => String::new(),
            },
        };
        let fragment = if hash.is_empty() { String::new() } else { format!("#{hash}") };
        // replaceState, not location.replace: putting back an empty fragment that way would reload.
        let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&format!("{path}{search}{fragment}")));
    }

    pub fn reload_projects(&self) {
        self.reload_projects_then(|| {});
    }

    /// Reloads the projects; `then` runs once the new list is in.
    fn reload_projects_then(&self, then: impl FnOnce() + 'static) {
        let state = *self;
        spawn_local(async move {
            // Names can change (an admin renames someone), so who is on the team comes with them.
            let loaded = async {
                let projects = api::call::<Vec<Project>>("projects", json!({ "include_archived": false })).await?;
                let people = api::call::<Vec<ProjectPerson>>("project_people", json!({})).await?;
                Ok::<_, ApiError>((projects, people, api::me().await?, api::team().await?))
            };
            match loaded.await {
                Ok((projects, people, me, team)) => {
                    state.follow_rename(&me.name);
                    replace(state.me, Some(me));
                    replace(state.team, team);
                    replace(state.people, people);
                    let current = state.project_id.get_untracked();
                    let still_there = current.filter(|id| projects.iter().any(|project| &project.id == id));
                    let wanted = state.wanted_key.get_untracked();
                    let from_address = wanted
                        .as_ref()
                        .and_then(|key| projects.iter().find(|project| &project.key == key))
                        .map(|project| project.id.clone());
                    let unknown = wanted.filter(|_| from_address.is_none());
                    state.wanted_key.set(None);
                    let first = projects.first().map(|project| project.id.clone());
                    replace(state.projects, projects);
                    // A dragged project that is gone never ends its drag.
                    let order = state.project_order();
                    let dragged =
                        state.reordering.get_untracked().filter(|reorder| reorder.list == sidebar::DragList::Projects);
                    if dragged.is_some_and(|reorder| !order.contains(&reorder.dragged)) {
                        state.reordering.set(None);
                    }
                    match still_there.or(from_address).or(first) {
                        Some(id) => state.use_project(id),
                        None => state.project_id.set(None),
                    }
                    if let Some(key) = unknown {
                        state.unknown_key(&key);
                    }
                    if state.page.get_untracked() != Page::Project {
                        state.reload_all_tasks();
                    }
                    then();
                }
                Err(error) => state.report(error),
            }
        });
    }

    /// Puts a project's new key in the address, in place of the old one, so reload and Back keep
    /// working.
    fn rewrite_address(&self, project_id: &str, key: &str) {
        let showing = self.page.get_untracked() == Page::Project
            && self.project_id.get_untracked().as_deref() == Some(project_id)
            && self.project_key(project_id) == key;
        let Some(location) = web_sys::window().map(|window| window.location()) else { return };
        if let (true, Ok(path)) = (showing, location.pathname()) {
            let _ = location.replace(&format!("{path}#{}", address::format(key, self.tab.get_untracked())));
        }
    }

    pub fn reload_board(&self) {
        let state = *self;
        let Some(project_id) = self.project_id.get_untracked() else { return };
        // A redraw would drop a drag in progress, cut a glide short, or lose a lane name being
        // typed, so the reload waits.
        let wait = self.settle_until.get_untracked() - js_sys::Date::now();
        if self.dragging.get_untracked().is_some()
            || self.reordering.with_untracked(Option::is_some)
            || self.renaming_lane.get_untracked().is_some()
            || wait > 0.0
        {
            set_timeout(move || state.reload_board(), Duration::from_millis(wait.max(200.0) as u64));
            return;
        }
        spawn_local(async move {
            let generation = state.board_generation.get_value();
            match fetch_board(&project_id).await {
                Ok(board) => {
                    if state.board_generation.get_value() == generation {
                        state.board_cache.update_value(|cache| {
                            cache.insert(project_id.clone(), board.clone());
                        });
                    }
                    if state.project_id.get_untracked().as_deref() != Some(project_id.as_str()) {
                        return;
                    }
                    // The name field may have opened, or a drag started, while this was loading.
                    if state.renaming_lane.get_untracked().is_some() || state.reordering.with_untracked(Option::is_some)
                    {
                        state.reload_board();
                        return;
                    }
                    state.show_board(project_id, board);
                    state.prefetch_boards();
                }
                Err(error) => state.report(error),
            }
        });
    }

    /// Puts a project's board (fresh, or kept from earlier) on the page.
    fn show_board(&self, project_id: String, board: BoardData) {
        let state = *self;
        let BoardData { lanes, tasks, labels, modules, pins, activity, arrivals, assignments, blocked, reminders } =
            board;
        let scope_gone = state.scope.with_untracked(|scope| match scope {
            Some(Scope::Module(id)) => !modules.iter().any(|module| &module.id == id),
            Some(Scope::Label(id)) => !labels.iter().any(|label| &label.id == id),
            None => false,
        });
        if scope_gone {
            state.scope.set(None);
        }
        let mut filters = state.filters.get_untracked();
        let mut dropped = filters.retain_labels(&labels);
        // Only once `me` says which types there are.
        if let Some(me) = state.me.get_untracked() {
            dropped |= filters.retain_device_types(&me.device_types);
        }
        if dropped {
            state.filters.set(filters);
        }
        state.merge_activity(activity);
        let ids: Vec<String> = tasks.iter().map(|task| task.data.id.clone()).collect();
        state.merge_arrivals(&ids, arrivals);
        state.merge_assignments(&ids, assignments);
        state.merge_blocked(&ids, blocked);
        replace(state.reminders, reminders);
        replace(state.pins, pins);
        replace(state.lanes, lanes);
        replace(state.tasks, tasks);
        replace(state.labels, labels);
        replace(state.modules, modules);
        replace(state.lanes_of, Some(project_id));
        state.revision.update(|revision| *revision += 1);
    }

    /// Fetches, one at a time and in the background, the boards of the projects not kept yet, so
    /// switching to one draws it at once.
    fn prefetch_boards(&self) {
        let state = *self;
        if state.prefetching.get_value() {
            return;
        }
        let missing: Vec<String> = state.projects.with_untracked(|projects| {
            state.board_cache.with_value(|cache| {
                projects.iter().map(|project| project.id.clone()).filter(|id| !cache.contains_key(id)).collect()
            })
        });
        if missing.is_empty() {
            return;
        }
        state.prefetching.set_value(true);
        let generation = state.board_generation.get_value();
        spawn_local(async move {
            for project_id in missing {
                let Ok(board) = fetch_board(&project_id).await else { continue };
                // A change while this was loading makes what it fetched out of date.
                if state.board_generation.get_value() != generation {
                    break;
                }
                state.board_cache.update_value(|cache| {
                    cache.insert(project_id, board);
                });
            }
            state.prefetching.set_value(false);
        });
    }

    /// Forgets the boards kept for switching: the store changed, so they may be out of date.
    fn forget_boards(&self) {
        self.board_generation.update_value(|generation| *generation += 1);
        self.board_cache.update_value(HashMap::clear);
    }

    /// Loads every project's tasks and labels, for My work and Team.
    pub fn reload_all_tasks(&self) {
        let state = *self;
        if self.wait_for_drag(State::reload_all_tasks) {
            return;
        }
        let project_ids: Vec<String> =
            self.projects.with_untracked(|projects| projects.iter().map(|project| project.id.clone()).collect());
        // The Team page loads only what it shows; elsewhere every item is needed (Home's progress).
        let team_page = self.page.get_untracked() == Page::Team;
        let period = self.team_view.with_untracked(|view| view.period);
        spawn_local(async move {
            let loaded = async {
                let mut tasks = if team_page { fetch_team_tasks(period).await? } else { Vec::new() };
                let mut labels = Vec::new();
                let mut activity = HashMap::new();
                let mut arrivals = HashMap::new();
                let mut assignments = HashMap::new();
                let mut blocked = Vec::new();
                let reminders = api::call::<Vec<reminders::Reminder>>("reminders", json!({})).await?;
                for project_id in project_ids {
                    let arguments = json!({ "project_id": project_id });
                    if !team_page {
                        tasks.extend(api::call::<Vec<Task>>("tasks", arguments.clone()).await?);
                    }
                    labels.extend(api::call::<Vec<Label>>("labels", arguments.clone()).await?);
                    activity.extend(api::call::<HashMap<String, i64>>("task_activity", arguments).await?);
                    arrivals.extend(
                        api::call::<HashMap<String, cues::Arrival>>("task_arrivals", arrivals_arguments(&project_id))
                            .await?,
                    );
                    assignments.extend(
                        api::call::<HashMap<String, cues::Assignment>>(
                            "task_assignments",
                            arrivals_arguments(&project_id),
                        )
                        .await?,
                    );
                    blocked.extend(
                        api::call::<Vec<String>>("blocked_task_ids", json!({ "project_id": project_id })).await?,
                    );
                }
                Ok::<_, ApiError>((tasks, labels, activity, arrivals, assignments, blocked, reminders))
            };
            match loaded.await {
                Ok((tasks, labels, activity, arrivals, assignments, blocked, reminders)) => {
                    replace(state.reminders, reminders);
                    state.merge_activity(activity);
                    let ids: Vec<String> = tasks.iter().map(|task| task.data.id.clone()).collect();
                    state.merge_arrivals(&ids, arrivals);
                    state.merge_assignments(&ids, assignments);
                    state.merge_blocked(&ids, blocked);
                    replace(state.all_labels, labels);
                    if team_page {
                        state.take_team_tasks(period, tasks);
                    } else {
                        replace(state.all_tasks, tasks);
                    }
                    state.revision.update(|revision| *revision += 1);
                }
                Err(error) => {
                    if team_page {
                        state.team_failed.set(Some(period));
                    }
                    state.report(error);
                }
            }
        });
    }

    /// Reloads what the open page shows.
    fn refresh(&self) {
        // A change can touch other projects too (Move to Project), so the kept boards go.
        self.forget_boards();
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
        let minute = this_minute();
        if state.minute.get_untracked() != minute {
            state.minute.set(minute);
        }
        spawn_local(async move {
            let Ok(version) = api::call::<i64>("data_version", json!({})).await else { return };
            let previous = state.data_version.get_untracked();
            state.data_version.set(Some(version));
            if previous.is_some_and(|previous| previous != version) {
                state.forget_boards();
                state.reload_projects();
            }
        });
    }
}

/// Covers the page while a project's board loads, so the previous project's lanes never show under
/// the new name. Fades in only after a moment (`style.css`), so a quick load shows nothing.
#[component]
fn ProjectLoading() -> impl IntoView {
    let state = expect_context::<State>();
    move || {
        let loading = state.me.with(Option::is_some)
            && state.page.get() == Page::Project
            && state.project_id.with(Option::is_some)
            && !state.board_loaded();
        loading.then(|| {
            let name = state.project().map(|project| project.name).unwrap_or_default();
            view! {
                <div class="page-loading" role="status" aria-live="polite">
                    <div class="loading-card">
                        <span class="spinner" aria-hidden="true"></span>
                        <span>{format!("Loading {name}…")}</span>
                    </div>
                </div>
            }
        })
    }
}

/// What a project's board needs.
#[derive(Clone)]
struct BoardData {
    lanes: Vec<Lane>,
    tasks: Vec<Task>,
    labels: Vec<Label>,
    modules: Vec<Module>,
    pins: Vec<Pin>,
    activity: HashMap<String, i64>,
    arrivals: HashMap<String, cues::Arrival>,
    assignments: HashMap<String, cues::Assignment>,
    blocked: Vec<String>,
    reminders: Vec<reminders::Reminder>,
}

/// Fetches a project's board, its calls all at once.
async fn fetch_board(project_id: &str) -> Result<BoardData, ApiError> {
    let arguments = json!({ "project_id": project_id });
    let (lanes, tasks, labels, modules, pins, activity, arrivals, assignments, blocked, reminders) = futures::try_join!(
        api::call::<Vec<Lane>>("lanes", arguments.clone()),
        api::call::<Vec<Task>>("tasks", arguments.clone()),
        api::call::<Vec<Label>>("labels", arguments.clone()),
        api::call::<Vec<Module>>("modules", arguments.clone()),
        api::call::<Vec<Pin>>("pins", arguments.clone()),
        api::call::<HashMap<String, i64>>("task_activity", arguments.clone()),
        api::call::<HashMap<String, cues::Arrival>>("task_arrivals", arrivals_arguments(project_id)),
        api::call::<HashMap<String, cues::Assignment>>("task_assignments", arrivals_arguments(project_id)),
        api::call::<Vec<String>>("blocked_task_ids", arguments.clone()),
        api::call::<Vec<reminders::Reminder>>("reminders", json!({})),
    )?;
    Ok(BoardData { lanes, tasks, labels, modules, pins, activity, arrivals, assignments, blocked, reminders })
}

/// The Team page's items, with those finished in `period`.
async fn fetch_team_tasks(period: DonePeriod) -> Result<Vec<Task>, ApiError> {
    let since = period.since(js_sys::Date::now() as i64, month_start());
    api::call::<Vec<Task>>("team_tasks", json!({ "done_since": since })).await
}

/// Local midnight on the 1st of this month (ms since 1970).
pub fn month_start() -> i64 {
    let now = js_sys::Date::new_0();
    js_sys::Date::new_with_year_month_day(now.get_full_year(), now.get_month() as i32, 1).get_time() as i64
}

fn stored_team_view(name: &str) -> TeamView {
    let key = team_view::storage_key(name);
    let stored = sidebar::storage().and_then(|storage| storage.get_item(&key).ok().flatten());
    TeamView::from_stored(stored.as_deref())
}

fn store_team_view(name: &str, view: &TeamView) {
    if let Some(storage) = sidebar::storage() {
        let _ = storage.set_item(&team_view::storage_key(name), &view.to_stored());
    }
}

/// Now, rounded down to the minute (ms since 1970).
fn this_minute() -> i64 {
    let now = js_sys::Date::now() as i64;
    now - now % 60_000
}

/// `task_arrivals` arguments: arrivals in the last [`cues::NEW_HOURS`].
fn arrivals_arguments(project_id: &str) -> Value {
    let since = js_sys::Date::now() as i64 - cues::NEW_HOURS * 60 * 60 * 1000;
    json!({ "project_id": project_id, "since": since })
}

/// Whether a key press went to something that takes text.
fn typing_in(event: &web_sys::Event) -> bool {
    let fields = "input, textarea, select, [contenteditable]:not([contenteditable='false'])";
    let target = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok());
    target.is_some_and(|target| target.closest(fields).ok().flatten().is_some())
}

/// Whether a key press went to something inside the task panel.
fn in_panel(event: &web_sys::Event) -> bool {
    let target = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok());
    target.is_some_and(|target| target.closest(".panel").ok().flatten().is_some())
}

/// What the page is doing as a key press arrives, for the shortcuts.
fn situation(state: State, event: &web_sys::KeyboardEvent) -> Situation {
    let page = state.page.get_untracked();
    Situation {
        typing: typing_in(event),
        in_panel: in_panel(event),
        handled: event.default_prevented(),
        busy: state.menu.with_untracked(Option::is_some)
            || state.dialog.with_untracked(Option::is_some)
            || state.searching.get_untracked()
            || state.project_list.get_untracked()
            || state.adding_project.get_untracked()
            || state.renaming_project.get_untracked()
            || state.renaming_lane.with_untracked(Option::is_some),
        signed_in: state.me.with_untracked(Option::is_some),
        has_projects: !state.projects.with_untracked(Vec::is_empty),
        project_page: page == Page::Project,
        has_project: state.project_id.with_untracked(Option::is_some),
        item_open: state.selected.get_untracked().is_some_and(|id| state.find_task(&id).is_some()),
    }
}

/// Whether the sidebar starts hidden; shown when storage can't be read.
fn stored_sidebar_hidden() -> bool {
    let stored = sidebar::storage().and_then(|storage| storage.get_item(SIDEBAR_KEY).ok().flatten());
    shortcuts::sidebar_hidden_from_stored(stored.as_deref())
}

/// Puts focus back on the All projects button.
fn focus_all_projects() {
    let button = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector(".all-projects-button").ok().flatten())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(button) = button {
        let _ = button.focus();
    }
}

/// Today's date in the browser's local time zone, `YYYY-MM-DD`.
/// The browser's `getTimezoneOffset()` at `at` (milliseconds since 1970), for `time::local_date`.
pub fn timezone_offset(at: i64) -> i64 {
    js_sys::Date::new(&JsValue::from_f64(at as f64)).get_timezone_offset() as i64
}

/// `time::relative` with dates in the browser's time zone.
pub fn relative_time(now: i64, at: i64) -> String {
    crate::time::relative_local(now, at, timezone_offset(at))
}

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

const POWER_TOOLS_KEY: &str = "openboard.power_tools";
/// The level this browser last showed its "Your view" note for.
const LEVEL_SEEN_KEY: &str = "openboard.level.seen";

fn stored_power_tools() -> Option<bool> {
    match sidebar::storage()?.get_item(POWER_TOOLS_KEY).ok()??.as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// Keeps this person's level from `me`, and opens the "Your view" note when it went up since this
/// browser last saw it.
fn take_level(state: State, me: &Me) {
    state.level.set(me.level);
    if me.role == Role::Admin {
        return;
    }
    let Some(storage) = sidebar::storage() else { return };
    let seen = storage.get_item(LEVEL_SEEN_KEY).ok().flatten().and_then(|word| Level::from_word(&word));
    if crate::level::announce(seen, me.level) {
        state.dialog.set(Some(Dialog::YourView { raised: true }));
    }
    let _ = storage.set_item(LEVEL_SEEN_KEY, me.level.word());
}

/// The stored choices; the defaults when storage can't be read.
fn stored_appearance() -> Appearance {
    let storage = sidebar::storage();
    let read = |key: &str| storage.as_ref().and_then(|storage| storage.get_item(key).ok().flatten());
    Appearance {
        surface: Surface::from_stored(read(SURFACE_KEY).as_deref()),
        scheme: Scheme::from_stored(read(SCHEME_KEY).as_deref()),
    }
}

fn store_appearance(appearance: Appearance) {
    let Some(storage) = sidebar::storage() else { return };
    let _ = storage.set_item(SURFACE_KEY, appearance.surface.word());
    let _ = storage.set_item(SCHEME_KEY, appearance.scheme.word());
}

fn session_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok().flatten()
}

/// The stored Display choices; the defaults when storage can't be read.
fn stored_display() -> Display {
    let stored = sidebar::storage().and_then(|storage| storage.get_item(DISPLAY_KEY).ok().flatten());
    Display::from_stored(stored.as_deref())
}

fn store_display(display: Display) {
    if let Some(storage) = sidebar::storage() {
        let _ = storage.set_item(DISPLAY_KEY, &display.to_stored());
    }
}

/// Puts the choices on `<html>`, where style.css reads them.
fn apply_appearance(appearance: Appearance) {
    let document = web_sys::window().and_then(|window| window.document());
    let Some(root) = document.and_then(|document| document.document_element()) else { return };
    let classes = root.class_list();
    let _ = match html_class(appearance.surface) {
        Some(class) => classes.add_1(class),
        None => classes.remove_1(Surface::Solid.word()),
    };
    let _ = match appearance.scheme.data_theme() {
        Some(theme) => root.set_attribute("data-theme", theme),
        None => root.remove_attribute("data-theme"),
    };
}

/// Writes the spring easings on `<html>` once, where style.css reads them.
fn apply_springs() {
    let document = web_sys::window().and_then(|window| window.document());
    let Some(root) = document.and_then(|document| document.document_element()) else { return };
    let Ok(root) = root.dyn_into::<web_sys::HtmlElement>() else { return };
    let style = root.style();
    for (name, value) in spring::root_properties() {
        let _ = style.set_property(&name, &value);
    }
}

#[component]
pub fn App() -> impl IntoView {
    let state = State::new();
    provide_context(state);

    // Before the first render, so the page never flashes the wrong surfaces.
    apply_appearance(state.appearance.get_untracked());
    apply_springs();
    let lens_on = lens::enable_if_supported();
    Effect::new(move |previous: Option<Appearance>| {
        let appearance = state.appearance.get();
        apply_appearance(appearance);
        // Only a choice is stored, not what was just read.
        if previous.is_some_and(|previous| previous != appearance) {
            store_appearance(appearance);
        }
        appearance
    });
    Effect::new(move |previous: Option<Display>| {
        let display = state.display.get();
        if previous.is_some_and(|previous| previous != display) {
            store_display(display);
        }
        display
    });
    Effect::new(move |previous: Option<Sort>| {
        let chosen = state.sort.get();
        if previous.is_some_and(|previous| previous != chosen) {
            sort::store_sort(chosen);
        }
        chosen
    });
    Effect::new(move |_| {
        let Some(project_id) = state.project_id.get() else { return };
        let text = state.filters.with(|chosen| state.scope.with(|scope| filters::to_stored(chosen, scope.as_ref())));
        state.store_filters(&project_id, text);
    });
    let theme = Memo::new(move |_| state.space_theme());

    state.read_address();
    spawn_local(async move {
        let loaded = async { Ok::<_, ApiError>((api::me().await?, api::team().await?)) };
        match loaded.await {
            Ok((me, team)) => {
                take_level(state, &me);
                // Before `me`, so the first load asks for the saved period.
                state.team_view.set(stored_team_view(&me.name));
                state.me.set(Some(me));
                state.team.set(team);
                state.reload_projects();
                set_interval(move || state.poll(), POLL_INTERVAL);
            }
            Err(error) => state.report(error),
        }
    });

    let _address = window_event_listener(ev::hashchange, move |_| state.follow_address());
    // Back and Forward to Home, whose address has no fragment, may change no hash.
    let _history = window_event_listener(ev::popstate, move |_| state.follow_address());

    let sequence = StoredValue::new(Sequence::default());
    let _keys = window_event_listener(ev::keydown, move |event| {
        let command = event.ctrl_key() || event.meta_key();
        if command && event.key().eq_ignore_ascii_case("k") {
            sequence.set_value(Sequence::default());
            event.prevent_default();
            // A dialog stays the one thing open; the palette waits until it closes.
            if state.dialog.get_untracked().is_none() {
                state.open_search();
            }
        } else if event.alt_key() && event.shift_key() && !command {
            let direction = match event.key().as_str() {
                "ArrowLeft" => Direction::Previous,
                "ArrowRight" => Direction::Next,
                _ => return,
            };
            sequence.set_value(Sequence::default());
            if typing_in(&event)
                || state.searching.get_untracked()
                || state.dialog.get_untracked().is_some()
                || !state.shows_untracked(Feature::Swipes)
            {
                return;
            }
            event.prevent_default();
            state.menu.set(None);
            replace(state.project_list, false);
            state.step_project(direction);
        } else if event.key() == "Escape" {
            sequence.set_value(Sequence::default());
            if state.menu.get_untracked().is_some() {
                board_menus::close_menu(state, true);
            } else if state.project_list.get_untracked() {
                state.project_list.set(false);
                focus_all_projects();
            } else if state.dialog.get_untracked().is_some() {
                state.dialog.set(None);
            } else if state.searching.get_untracked() {
                state.searching.set(false);
            } else if typing_in(&event) {
                // Escape in a field leaves the field, never the panel: an unsaved title or notes
                // draft would go with it.
                if let Some(field) = event.target().and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok()) {
                    let _ = field.blur();
                }
            } else {
                state.selected.set(None);
            }
        } else if state.shows_untracked(Feature::Shortcuts) {
            let press = Press {
                key: event.key(),
                ctrl: event.ctrl_key(),
                meta: event.meta_key(),
                alt: event.alt_key(),
                shift: event.shift_key(),
            };
            let situation = situation(state, &event);
            let now = js_sys::Date::now();
            let shortcut =
                sequence.try_update_value(|sequence| shortcuts::decide(&press, &situation, sequence, now)).flatten();
            if let Some(shortcut) = shortcut {
                // Or the key would be typed into the field it opens.
                event.prevent_default();
                keys::dispatch(state, shortcut);
            }
        }
    });

    view! {
        <div
            class="shell"
            class:sidebar-hidden=move || state.sidebar_hidden.get()
            style=move || theme.with(theme::css_variables)
        >
            {lens_on.then(|| view! { <lens::LensFilters /> })}
            <liquid::LiquidFilters />
            <Sidebar />
            // The palette acts as a modal: hide what is behind it from focus and assistive technology.
            <main class="page" aria-hidden=move || state.searching.get().then_some("true") inert=move || state.searching.get()>
                {move || state.preview.get().map(|level| view! {
                    <div class="preview-bar" role="status">
                        <span>{format!("Previewing {}: the page as a member at that level sees it.", level.title())}</span>
                        <button type="button" class="button subtle" on:click=move |_| state.preview.set(None)>"Stop Preview"</button>
                    </div>
                })}
                <PageHeader />
                // Other pages don't follow the current project, so opening an item from another one
                // leaves them, and their scroll, as they were.
                {move || match (state.me.get().is_some(), state.page.get(), state.page.get() == Page::Project && state.project_id.get().is_some()) {
                    (false, _, _) => view! { <p class="empty">"Loading…"</p> }.into_any(),
                    (true, Page::Home, _) => view! { <home::Home /> }.into_any(),
                    (true, Page::MyWork, _) => view! { <people::MyWork /> }.into_any(),
                    (true, Page::Team, _) => view! { <people::TeamPage /> }.into_any(),
                    (true, Page::Organization, _) => view! { <org::OrganizationPage /> }.into_any(),
                    (true, Page::Project, false) => view! { <NoProjects /> }.into_any(),
                    (true, Page::Project, true) => match state.shown_tab() {
                        Tab::Board => match state.shown_layout() {
                            Layout::Board => view! { <board::Board /> }.into_any(),
                            Layout::List => view! { <board::List /> }.into_any(),
                        },
                        Tab::Overview => view! { <planning::Overview /> }.into_any(),
                        Tab::Modules => view! { <planning::ModulesPage /> }.into_any(),
                        Tab::Labels => view! { <planning::LabelsPage /> }.into_any(),
                        Tab::Archived => view! { <planning::ArchivedPage /> }.into_any(),
                    },
                }}
                <ProjectLoading />
            </main>
            <Show when=move || state.selected.get().is_some()>
                <panel::TaskPanel />
            </Show>
            <Show when=move || state.searching.get()>
                <search::SearchPalette />
            </Show>
            <board_menus::MenuHost />
            <board_menus::DialogHost />
            <SortHint />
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
    // Made once, so reloads and project switches leave the sections as they were.
    let (pinned, modules, labels) =
        (sidebar::fold_signal("pinned"), sidebar::fold_signal("modules"), sidebar::fold_signal("labels"));
    let node = NodeRef::<html::Aside>::new();
    sidebar::listen_for_swipes(state, node);
    sidebar::drive_slide(state);
    let mode = Memo::new(move |_| state.space_theme().mode);
    view! {
        <aside class="sidebar" node_ref=node data-space-mode=move || mode.get().word() aria-hidden=move || state.searching.get().then_some("true") inert=move || state.searching.get()>
            <div class="brand">"OpenBoard"</div>
            <nav class="views" aria-label="People">
                <button class="project" class:selected=move || state.page.get() == Page::Home on:click=move |_| state.open_page(Page::Home)>
                    <span class="view-icon" aria-hidden="true">"⌂"</span>
                    <span class="project-name">"Home"</span>
                </button>
                <button class="project" class:selected=move || state.page.get() == Page::MyWork on:click=move |_| state.open_page(Page::MyWork)>
                    <span class="view-icon" aria-hidden="true">"◉"</span>
                    <span class="project-name">"My work"</span>
                </button>
                <button class="project" class:selected=move || state.page.get() == Page::Team on:click=move |_| state.open_page(Page::Team)>
                    <span class="view-icon" aria-hidden="true">"◎"</span>
                    <span class="project-name">"Team"</span>
                </button>
                <Show when=move || state.is_admin()>
                    <button class="project" class:selected=move || state.page.get() == Page::Organization on:click=move |_| state.open_page(Page::Organization)>
                        <span class="view-icon" aria-hidden="true">"⊞"</span>
                        <span class="project-name">"Organization"</span>
                    </button>
                </Show>
            </nav>
            <div class="space-area">
                <sidebar::SpaceHeader />
                <Show when=move || state.shows(Feature::ProjectTabs)>
                    <sidebar::ProjectTabs />
                    <sidebar::PinnedSection folded=pinned />
                    <sidebar::ModulesSection folded=modules />
                    <sidebar::LabelsSection folded=labels />
                </Show>
            </div>
            <div class="sidebar-footer">
                <div class="whoami">
                    {move || state.me.get().map(|me| format!("{} · {}", me.name, if me.role == Role::Admin { "admin" } else { "member" }))}
                </div>
                <sidebar::AppearanceButton />
            </div>
            <sidebar::NewProjectField />
            <sidebar::SpaceBar />
        </aside>
    }
}

#[component]
fn PageHeader() -> impl IntoView {
    let state = expect_context::<State>();
    let on_board = move || state.page.get() == Page::Project && state.shown_tab() == Tab::Board;
    let filtering = move || on_board() && state.shows(Feature::Filters);
    let new_module = move || {
        state.page.get() == Page::Project
            && state.tab.get() == Tab::Modules
            && state.project_id.get().is_some()
            && state.is_admin()
    };
    view! {
        <header class="page-header">
            {move || state.sidebar_hidden.get().then(|| view! {
                <button
                    type="button"
                    class="button show-sidebar"
                    aria-label="Show sidebar"
                    title="Show sidebar (\\)"
                    on:click=move |_| state.set_sidebar_hidden(false)
                >
                    <svg class="lane-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4h10M3 8h10M3 12h10" /></svg>
                </button>
            })}
            <div class="page-title">
                <h1>{move || match state.page.get() {
                    Page::Home => crate::home::greeting(js_sys::Date::new_0().get_hours()).to_string(),
                    Page::Project => match state.project() {
                        Some(project) if state.shown_tab() == Tab::Archived => format!("Archived in {}", project.name),
                        Some(project) => project.name,
                        None => String::new(),
                    },
                    Page::MyWork => "My work".to_string(),
                    Page::Team => "Team".to_string(),
                    Page::Organization => "Organization".to_string(),
                }}</h1>
                {move || (state.page.get() == Page::Home).then(|| view! {
                    <p class="muted page-date">{crate::home::full_date(&today())}</p>
                })}
            </div>
            {move || filtering().then(|| view! { <ScopeChip /> <FilterChips /> })}
            <div class="tools">
                <Show when=on_board>
                <input
                    class="filter"
                    type="search"
                    placeholder="Filter"
                    aria-label="Filter work items"
                    prop:value=move || state.filter.get()
                    on:input=move |event| state.filter.set(event_target_value(&event))
                />
                <Show when=move || state.shows(Feature::Filters)>
                <button
                    class="button"
                    class:primary=move || state.only_mine.get()
                    aria-pressed=move || state.only_mine.get().to_string()
                    title="Show only items assigned to you"
                    on:click=move |_| state.only_mine.update(|only| *only = !*only)
                >"Mine"</button>
                <button
                    type="button"
                    class="button"
                    aria-label="Filters"
                    aria-haspopup="menu"
                    aria-expanded=move || menu_open(state, &MenuKind::Filters).to_string()
                    data-filters-options=""
                    on:click=move |event| sidebar::toggle_menu(state, MenuKind::Filters, &event)
                >
                    "Filters"
                    {move || {
                        let count = active_filters(state);
                        (count > 0).then(|| view! { <span class="filters-badge" aria-hidden="true">{count}</span> })
                    }}
                </button>
                <SortControl />
                </Show>
                <Show when=move || state.shows(Feature::Display)>
                <button
                    type="button"
                    class="button"
                    aria-label="Display"
                    aria-haspopup="menu"
                    aria-expanded=move || menu_open(state, &MenuKind::Display).to_string()
                    data-display-options=""
                    on:click=move |event| sidebar::toggle_menu(state, MenuKind::Display, &event)
                >"Display"</button>
                </Show>
                <Show when=move || state.shows(Feature::Filters)>
                <div class="segmented" role="group" aria-label="Layout">
                    <liquid::LiquidLayer items="button" selected=".active" />
                    <button
                        type="button"
                        class:active=move || state.layout.get() == Layout::Board
                        aria-pressed=move || (state.layout.get() == Layout::Board).to_string()
                        on:click=move |_| state.layout.set(Layout::Board)
                    >"Board"</button>
                    <button
                        type="button"
                        class:active=move || state.layout.get() == Layout::List
                        aria-pressed=move || (state.layout.get() == Layout::List).to_string()
                        on:click=move |_| state.layout.set(Layout::List)
                    >"List"</button>
                </div>
                </Show>
                </Show>
                {move || new_module().then(|| view! {
                    <button
                        type="button"
                        class="button primary"
                        on:click=move |_| state.dialog.set(Some(Dialog::ModuleEditor(None)))
                    >"New Module"</button>
                })}
                <Show when=move || state.projects.with(|projects| !projects.is_empty())>
                    <button
                        type="button"
                        class="button new-item"
                        aria-label="New Work Item"
                        title="New Work Item (N)"
                        on:click=move |_| state.open_new_work_item()
                    >
                        <svg class="lane-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v10M3 8h10" /></svg>
                        <span class="new-item-text">"New Work Item"</span>
                    </button>
                </Show>
                <button class="button" title="Search all projects (Ctrl K)" on:click=move |_| state.open_search()>
                    "Search"<kbd>"Ctrl K"</kbd>
                </button>
            </div>
        </header>
    }
}

fn menu_open(state: State, kind: &MenuKind) -> bool {
    state.menu.with(|menu| menu.as_ref().is_some_and(|open| &open.kind == kind))
}

fn active_filters(state: State) -> usize {
    state.filters.with(|chosen| state.scope.with(|scope| filters::badge_count(chosen, scope.as_ref())))
}

/// A chip per Filters section in use, and "Clear all" once two filters are on.
#[component]
fn FilterChips() -> impl IntoView {
    let state = expect_context::<State>();
    let chips = Memo::new(move |_| state.filters.with(|chosen| state.labels.with(|labels| chosen.chips(labels))));
    let several = Memo::new(move |_| active_filters(state) >= 2);
    view! {
        {move || chips.get().into_iter().map(|chip| {
            let (section, clear) = (chip.section, chip.clear);
            view! {
                <span class="scope-chip">
                    <span class="scope-name" title=chip.text.clone()>{chip.text.clone()}</span>
                    <button
                        type="button"
                        aria-label=clear
                        title=clear
                        on:click=move |_| state.filters.update(|chosen| chosen.clear(section))
                    >"×"</button>
                </span>
            }
        }).collect_view()}
        {move || several.get().then(|| view! {
            <button
                type="button"
                class="button clear-all"
                on:click=move |_| {
                    state.filters.set(Filters::default());
                    state.scope.set(None);
                }
            >"Clear all"</button>
        })}
    }
}

/// The module or label filter, with a button that removes it.
#[component]
fn ScopeChip() -> impl IntoView {
    let state = expect_context::<State>();
    move || -> Option<AnyView> {
        let (word, clear, name) = match state.scope.get()? {
            Scope::Module(id) => (
                "Module",
                "Clear module filter",
                state
                    .modules
                    .with(|modules| modules.iter().find(|module| module.id == id).map(|it| it.name.clone()))?,
            ),
            Scope::Label(id) => (
                "Label",
                "Clear label filter",
                state.labels.with(|labels| labels.iter().find(|label| label.id == id).map(|it| it.name.clone()))?,
            ),
        };
        let shown = format!("{word}: {name}");
        let chip = view! {
            <span class="scope-chip">
                <span class="scope-name" title=shown.clone()>{shown.clone()}</span>
                <button type="button" aria-label=clear title=clear on:click=move |_| state.scope.set(None)>"×"</button>
            </span>
        };
        Some(chip.into_any())
    }
}

#[component]
fn NoProjects() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <div class="empty">
            <h2>"No projects yet"</h2>
            <p>{move || if state.is_admin() {
                "Create the first one with the New project button at the bottom of the sidebar."
            } else {
                "Ask an admin to create a project for the team."
            }}</p>
        </div>
    }
}
