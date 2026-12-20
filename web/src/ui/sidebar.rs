//! 🪐 The sidebar's project space: its header, pins, modules and labels, the space bar that
//! switches projects, and the swipe and slide that go with it.

use std::time::Duration;

use leptos::ev;
use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::json;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};

use super::board::{ModuleGlyph, context_anchor, event_element, inside};
use super::board_menus::open_menu;
use super::{MenuKind, Page, State, Tab};
use crate::address::tab_key;
use crate::api;
use crate::icons::{ProjectIcon, project_icon};
use crate::level::Feature;
use crate::menu::{Anchor, Rect, Step, origin, origin_css, place, step};
use crate::model::{Pin, Project};
use crate::spaces::{
    Direction, PinnedRow, Scope, Swipe, fold_key, open_by_label, open_by_module, pinned_rows, reorder_index,
};
use crate::spring;

/// How long the slide in style.css lasts.
const SLIDE_MILLISECONDS: u64 = 250;

/// A project's icon in the project's color. With `dot`, a project without an icon shows a dot.
#[component]
pub fn ProjectIconView(icon: String, color: String, #[prop(optional)] dot: bool) -> impl IntoView {
    let shown = match project_icon(&icon) {
        ProjectIcon::Folder(_) if dot => view! { <span class="dot"></span> }.into_any(),
        ProjectIcon::Symbol(path) | ProjectIcon::Folder(path) => {
            view! { <svg viewBox="0 0 256 256" aria-hidden="true"><path d=path /></svg> }.into_any()
        }
        ProjectIcon::Emoji(emoji) => view! { <span class="emoji">{emoji}</span> }.into_any(),
    };
    view! { <span class=format!("project-icon color-{color}") aria-hidden="true">{shown}</span> }
}

/// Opens or closes `kind` under the button that was clicked.
pub(super) fn toggle_menu(state: State, kind: MenuKind, event: &web_sys::Event) {
    if state.menu.with_untracked(|menu| menu.as_ref().is_some_and(|open| open.kind == kind)) {
        state.menu.set(None);
    } else if let Some(button) = event_element(event, "button") {
        let rect = button.get_bounding_client_rect();
        let below = Rect { left: rect.left(), top: rect.top(), width: rect.width(), height: rect.height() };
        open_menu(state, kind, Anchor::Below(below));
    }
}

/// The button in the sidebar's footer that opens the Appearance menu.
#[component]
pub fn AppearanceButton() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <button
            type="button"
            class="appearance-button"
            aria-label="Appearance"
            title="Appearance"
            aria-haspopup="menu"
            aria-expanded=move || state.menu.with(|menu| {
                menu.as_ref().is_some_and(|open| open.kind == MenuKind::Appearance)
            }).to_string()
            data-appearance-options=""
            on:click=move |event| toggle_menu(state, MenuKind::Appearance, &event)
        ><svg class="lane-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M2.5 5h11M2.5 11h11" /><circle cx="6" cy="5" r="2" /><circle cx="10" cy="11" r="2" /></svg></button>
    }
}

/// The current project's icon, name, and menu.
#[component]
pub fn SpaceHeader() -> impl IntoView {
    let state = expect_context::<State>();
    let has_project = Memo::new(move |_| state.project().is_some());
    let name = move || state.project().map(|project| project.name).unwrap_or_default();
    view! {
        <Show when=move || has_project.get()>
            <div
                class="space-header"
                on:contextmenu=move |event| {
                    // The name field keeps the browser's own menu.
                    if event_element(&event, "input").is_some() {
                        return;
                    }
                    let Some(id) = state.project_id.get_untracked() else { return };
                    event.prevent_default();
                    if let Some(header) = event_element(&event, ".space-header") {
                        open_menu(state, MenuKind::Project(id), context_anchor(&event, &header));
                    }
                }
            >
                {move || state.project().map(|project| view! {
                    <ProjectIconView icon=project.icon color=project.color />
                })}
                // Depends on `renaming_project` alone, so a reload keeps what was typed.
                {move || if state.renaming_project.get() {
                    view! { <RenameProject /> }.into_any()
                } else {
                    view! { <span class="space-name" title=name>{name}</span> }.into_any()
                }}
                <button
                    type="button"
                    class="space-options"
                    aria-label="Project options"
                    title="Project options"
                    aria-haspopup="menu"
                    aria-expanded=move || state.menu.with(|menu| {
                        menu.as_ref().is_some_and(|open| matches!(open.kind, MenuKind::Project(_)))
                    }).to_string()
                    data-project-options=""
                    on:click=move |event| {
                        if let Some(id) = state.project_id.get_untracked() {
                            toggle_menu(state, MenuKind::Project(id), &event);
                        }
                    }
                ><svg class="lane-icon" viewBox="0 0 16 16" aria-hidden="true"><circle cx="3.5" cy="8" r="1.3" /><circle cx="8" cy="8" r="1.3" /><circle cx="12.5" cy="8" r="1.3" /></svg></button>
            </div>
            {move || {
                let lead = state.project_id.get().and_then(|id| state.lead_of(&id))?;
                Some(view! { <p class="space-lead">"Lead: "<span>{lead}</span></p> })
            }}
        </Show>
    }
}

/// A tab's `data-tab` attribute: its slug, `board` for Board.
fn tab_name(tab: Tab) -> &'static str {
    tab.slug().unwrap_or("board")
}

fn focus_tab(tab: Tab) {
    let selector = format!(".project-tabs [data-tab=\"{}\"]", tab_name(tab));
    let button = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector(&selector).ok().flatten())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(button) = button {
        let _ = button.focus();
    }
}

/// The current project's pages: Overview, Board, Modules, Labels.
#[component]
pub fn ProjectTabs() -> impl IntoView {
    let state = expect_context::<State>();
    let has_project = Memo::new(move |_| state.project().is_some());
    let current = Memo::new(move |_| (state.page.get() == Page::Project).then(|| state.tab.get()));
    let keydown = move |event: web_sys::KeyboardEvent| {
        // Alt+Shift+Arrow is the project switch.
        if event.alt_key() || event.ctrl_key() || event.meta_key() {
            return;
        }
        let Some(tab) = tab_key(current.get_untracked(), &event.key()) else { return };
        event.prevent_default();
        state.open_tab(tab);
        focus_tab(tab);
    };
    view! {
        <Show when=move || has_project.get()>
            <div class="project-tabs" role="tablist" aria-label="Project" on:keydown=keydown>
                <super::liquid::LiquidLayer items="button" selected="[aria-selected=\"true\"]" />
                {Tab::SHOWN.into_iter().map(|tab| {
                    let selected = move || current.get() == Some(tab);
                    // One tab takes the Tab key: the selected one, or Board when none is.
                    let reachable = move || {
                        tab == current.get().filter(|current| Tab::SHOWN.contains(current)).unwrap_or(Tab::Board)
                    };
                    view! {
                        <button
                            type="button"
                            role="tab"
                            data-tab=tab_name(tab)
                            aria-selected=move || selected().to_string()
                            tabindex=move || if reachable() { "0" } else { "-1" }
                            on:click=move |_| state.open_tab(tab)
                        >{tab.title()}</button>
                    }
                }).collect_view()}
            </div>
        </Show>
    }
}

fn focus_project_options() {
    let button = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector("[data-project-options]").ok().flatten())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(button) = button {
        let _ = button.focus();
    }
}

/// The project's name as a field: Enter saves, Escape or leaving it doesn't.
#[component]
fn RenameProject() -> impl IntoView {
    let state = expect_context::<State>();
    let id = state.project_id.get_untracked().unwrap_or_default();
    let name = state.projects.with_untracked(|projects| {
        projects.iter().find(|project| project.id == id).map(|project| project.name.clone()).unwrap_or_default()
    });
    let node = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = node.get() {
            let _ = input.focus();
            input.select();
        }
    });
    view! {
        <input
            node_ref=node
            class="space-rename"
            aria-label="Project name"
            value=name.clone()
            on:keydown=move |event| {
                let key = event.key();
                if key != "Enter" && key != "Escape" {
                    return;
                }
                event.stop_propagation();
                // Or Enter would go on to press the button that takes the focus.
                event.prevent_default();
                let typed = event_target_value(&event).trim().to_string();
                state.renaming_project.set(false);
                focus_project_options();
                if key == "Enter" && !typed.is_empty() && typed != name {
                    state.change("rename_project", json!({ "id": id, "name": typed }), move |_| state.reload_projects());
                }
            }
            on:blur=move |_| state.renaming_project.set(false)
        />
    }
}

pub(super) fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Whether a section starts folded, as this browser last left it. Open when that can't be read.
pub fn fold_signal(section: &str) -> RwSignal<bool> {
    let stored = storage().and_then(|storage| storage.get_item(&fold_key(section)).ok().flatten());
    RwSignal::new(stored.as_deref() == Some("1"))
}

fn store_fold(section: &str, folded: bool) {
    let Some(storage) = storage() else { return };
    let key = fold_key(section);
    let _ = if folded { storage.set_item(&key, "1") } else { storage.remove_item(&key) };
}

/// A titled part of the sidebar that folds away.
#[component]
fn SidebarSection(
    title: &'static str,
    section: &'static str,
    folded: RwSignal<bool>,
    children: Children,
) -> impl IntoView {
    let body = format!("sidebar-{section}");
    view! {
        <section class="space-section">
            <h3 class="section-title">
                <button
                    type="button"
                    aria-expanded=move || (!folded.get()).to_string()
                    aria-controls=body.clone()
                    on:click=move |_| {
                        folded.update(|folded| *folded = !*folded);
                        store_fold(section, folded.get_untracked());
                    }
                >
                    <svg class="chevron" viewBox="0 0 16 16" aria-hidden="true"><path d="M5 6l3 4 3-4" /></svg>
                    {title}
                </button>
            </h3>
            <div class="section-body" id=body hidden=move || folded.get()>{children()}</div>
        </section>
    }
}

/// What can be reordered by dragging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragList {
    Pins,
    Projects,
}

/// A pin or project being dragged to a new place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reorder {
    pub list: DragList,
    pub dragged: String,
    /// The id it would land before (`Some(None)`: at the end); None when it would stay put.
    target: Option<Option<String>>,
}

/// The ids of `list` in order: the current project's pins, or the projects.
fn order(state: State, list: DragList) -> Vec<String> {
    match list {
        DragList::Pins => {
            let project = state.project_id.get_untracked();
            let mut pins: Vec<Pin> = state.pins.get_untracked();
            pins.retain(|pin| Some(&pin.project_id) == project.as_ref());
            pins.sort_by_key(|pin| pin.sort_order);
            pins.into_iter().map(|pin| pin.id).collect()
        }
        DragList::Projects => state.project_order(),
    }
}

fn start_drag(state: State, list: DragList, id: &str, event: &web_sys::DragEvent) {
    if let Some(transfer) = event.data_transfer() {
        let _ = transfer.set_data("text/plain", id);
        transfer.set_effect_allowed("move");
    }
    state.reordering.set(Some(Reorder { list, dragged: id.to_string(), target: None }));
}

/// Points a drag over `list` at the place before `before`.
fn aim(state: State, list: DragList, before: Option<String>, event: &web_sys::DragEvent) {
    let Some(mut reorder) = state.reordering.get_untracked().filter(|reorder| reorder.list == list) else { return };
    event.prevent_default();
    event.stop_propagation();
    let target = reorder_index(&order(state, list), &reorder.dragged, before.as_deref()).map(|_| before);
    if reorder.target != target {
        reorder.target = target;
        state.reordering.set(Some(reorder));
    }
}

/// Over row `id`: before it in its first half, else before `next`, the row after it.
fn aim_at_row(state: State, list: DragList, id: &str, next: Option<String>, event: &web_sys::DragEvent) {
    let selector = match list {
        DragList::Pins => "[data-pin-id]",
        DragList::Projects => "[data-project-id]",
    };
    let Some(row) = event_element(event, selector) else { return };
    let rect = row.get_bounding_client_rect();
    let first_half = match list {
        DragList::Pins => f64::from(event.client_y()) < rect.top() + rect.height() / 2.0,
        DragList::Projects => f64::from(event.client_x()) < rect.left() + rect.width() / 2.0,
    };
    aim(state, list, if first_half { Some(id.to_string()) } else { next }, event);
}

/// Over the list itself: past its last row means the end; between rows keeps the last aim.
fn aim_at_list(state: State, list: DragList, event: &web_sys::DragEvent) {
    if state.reordering.with_untracked(|reorder| reorder.as_ref().is_none_or(|reorder| reorder.list != list)) {
        return;
    }
    event.prevent_default();
    let last = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|element| element.last_element_child());
    let past_last = last.is_some_and(|last| {
        let rect = last.get_bounding_client_rect();
        match list {
            DragList::Pins => f64::from(event.client_y()) > rect.bottom(),
            DragList::Projects => f64::from(event.client_x()) > rect.right(),
        }
    });
    if past_last {
        aim(state, list, None, event);
    }
}

/// Removes the drop indicator when the drag leaves the list.
fn leave_list(state: State, event: &web_sys::DragEvent) {
    let list = event.current_target().and_then(|target| target.dyn_into::<web_sys::Node>().ok());
    let into = event.related_target().and_then(|target| target.dyn_into::<web_sys::Node>().ok());
    if list.zip(into).is_some_and(|(list, into)| list.contains(Some(&into))) {
        return;
    }
    if let Some(mut reorder) = state.reordering.get_untracked()
        && reorder.target.is_some()
    {
        reorder.target = None;
        state.reordering.set(Some(reorder));
    }
}

fn finish_drag(state: State, event: &web_sys::DragEvent) {
    event.prevent_default();
    let Some(reorder) = state.reordering.get_untracked() else { return };
    state.reordering.set(None);
    let Some(before) = reorder.target else { return };
    let index = reorder_index(&order(state, reorder.list), &reorder.dragged, before.as_deref());
    let Some(index) = index else { return };
    let arguments = json!({ "id": reorder.dragged, "index": index });
    match reorder.list {
        DragList::Pins => state.change("move_pin", arguments, |_| {}),
        DragList::Projects => state.change("move_project", arguments, move |_| state.reload_projects()),
    }
}

/// Whether a drop on `list` would land before `before`.
fn is_target(state: State, list: DragList, before: Option<&str>) -> bool {
    state.reordering.with(|reorder| {
        reorder.as_ref().is_some_and(|reorder| {
            reorder.list == list && reorder.target.as_ref().is_some_and(|target| target.as_deref() == before)
        })
    })
}

/// The items pinned to the current project, shown while there are any.
#[component]
pub fn PinnedSection(folded: RwSignal<bool>) -> impl IntoView {
    let state = expect_context::<State>();
    let rows = Memo::new(move |_| {
        let project = state.project_id.get();
        let pins: Vec<Pin> = state
            .pins
            .with(|pins| pins.iter().filter(|pin| Some(&pin.project_id) == project.as_ref()).cloned().collect());
        state.tasks.with(|tasks| state.modules.with(|modules| pinned_rows(&pins, tasks, modules)))
    });
    view! {
        <Show when=move || rows.with(|rows| !rows.is_empty())>
            <SidebarSection title="Pinned" section="pinned" folded=folded>
                <div
                    class="pinned-rows"
                    class:drop-end=move || is_target(state, DragList::Pins, None)
                    on:dragover=move |event| aim_at_list(state, DragList::Pins, &event)
                    on:dragleave=move |event| leave_list(state, &event)
                    on:drop=move |event| finish_drag(state, &event)
                >
                    {move || {
                        let rows = rows.get();
                        let next_ids: Vec<Option<String>> = rows
                            .iter()
                            .skip(1)
                            .map(|row| Some(pin_of(row).id.clone()))
                            .chain([None])
                            .collect();
                        rows.into_iter()
                            .zip(next_ids)
                            .map(|(row, next_id)| view! { <PinRow row=row next_id=next_id /> })
                            .collect_view()
                    }}
                </div>
            </SidebarSection>
        </Show>
    }
}

fn pin_of(row: &PinnedRow) -> &Pin {
    match row {
        PinnedRow::Task { pin, .. } | PinnedRow::Module { pin, .. } => pin,
    }
}

/// A `div` and not a `button`, since Firefox starts no drag on a button.
#[component]
fn PinRow(row: PinnedRow, next_id: Option<String>) -> impl IntoView {
    let state = expect_context::<State>();
    let id = pin_of(&row).id.clone();
    let (content, title) = match &row {
        PinnedRow::Task { task, .. } => {
            let shown = task.display_id(&state.project_key(&task.data.project_id));
            let title = task.data.title.clone();
            (
                view! { <span class="task-id">{shown}</span><span class="row-name">{title.clone()}</span> }.into_any(),
                title,
            )
        }
        PinnedRow::Module { module, .. } => {
            let name = module.name.clone();
            (view! { <ModuleGlyph /><span class="row-name">{name.clone()}</span> }.into_any(), name)
        }
    };
    let open = move || match &row {
        PinnedRow::Task { task, .. } => state.select_task(task),
        PinnedRow::Module { module, .. } => state.set_scope(Some(Scope::Module(module.id.clone()))),
    };
    let clicked = open.clone();
    let (drag_id, over_id, marked_id, context_id, key_id) =
        (id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
    view! {
        <div
            class="pin-row"
            role="button"
            tabindex="0"
            title=title
            data-pin-id=id
            draggable=move || state.is_admin().then_some("true")
            class:drop-before=move || is_target(state, DragList::Pins, Some(&marked_id))
            on:click=move |_| clicked()
            on:keydown=move |event| {
                let key = event.key();
                if key == "Enter" || key == " " {
                    event.prevent_default();
                    open();
                } else if state.is_admin() && (key == "ContextMenu" || (key == "F10" && event.shift_key())) {
                    event.prevent_default();
                    if let Some(row) = event_element(&event, "[data-pin-id]") {
                        open_menu(state, MenuKind::Pin(key_id.clone()), inside(&row));
                    }
                }
            }
            on:contextmenu=move |event| {
                // Members keep the browser's own menu.
                if !state.is_admin() {
                    return;
                }
                event.prevent_default();
                if let Some(row) = event_element(&event, "[data-pin-id]") {
                    open_menu(state, MenuKind::Pin(context_id.clone()), context_anchor(&event, &row));
                }
            }
            on:dragstart=move |event| start_drag(state, DragList::Pins, &drag_id, &event)
            on:dragend=move |_| state.reordering.set(None)
            on:dragover=move |event| aim_at_row(state, DragList::Pins, &over_id, next_id.clone(), &event)
        >
            {content}
        </div>
    }
}

/// A module or label that narrows the board to its tasks; clicking the active one clears that.
fn scope_row(state: State, scope: Scope, name: String, dot: Option<String>, count: Signal<usize>) -> impl IntoView {
    let pressed = {
        let scope = scope.clone();
        Memo::new(move |_| state.scope.with(|current| current.as_ref() == Some(&scope)))
    };
    view! {
        <button
            type="button"
            class="space-row"
            title=name.clone()
            aria-pressed=move || pressed.get().to_string()
            on:click=move |_| {
                let next = (!pressed.get_untracked()).then(|| scope.clone());
                state.set_scope(next);
            }
        >
            {dot.map(|color| view! { <span class=format!("dot color-{color}") aria-hidden="true"></span> })}
            <span class="row-name">{name.clone()}</span>
            <span class="row-count">{move || count.get()}</span>
        </button>
    }
}

#[component]
pub fn ModulesSection(folded: RwSignal<bool>) -> impl IntoView {
    let state = expect_context::<State>();
    let counts = Memo::new(move |_| state.tasks.with(|tasks| open_by_module(tasks)));
    view! {
        <Show when=move || state.board_loaded() && state.modules.with(|modules| !modules.is_empty())>
            <SidebarSection title="Modules" section="modules" folded=folded>
                {move || state.modules.get().into_iter().map(|module| {
                    let id = module.id.clone();
                    let count = Signal::derive(move || counts.with(|counts| counts.get(&id).copied().unwrap_or(0)));
                    scope_row(state, Scope::Module(module.id), module.name, None, count)
                }).collect_view()}
            </SidebarSection>
        </Show>
    }
}

#[component]
pub fn LabelsSection(folded: RwSignal<bool>) -> impl IntoView {
    let state = expect_context::<State>();
    let counts = Memo::new(move |_| state.tasks.with(|tasks| open_by_label(tasks)));
    view! {
        <Show when=move || state.board_loaded() && state.labels.with(|labels| !labels.is_empty())>
            <SidebarSection title="Labels" section="labels" folded=folded>
                {move || state.labels.get().into_iter().map(|label| {
                    let id = label.id.clone();
                    let count = Signal::derive(move || counts.with(|counts| counts.get(&id).copied().unwrap_or(0)));
                    scope_row(state, Scope::Label(label.id), label.name, Some(label.color), count)
                }).collect_view()}
            </SidebarSection>
        </Show>
    }
}

/// The row at the bottom that lists every project.
#[component]
pub fn SpaceBar() -> impl IntoView {
    let state = expect_context::<State>();
    let all = NodeRef::<html::Button>::new();
    let nav = NodeRef::<html::Nav>::new();
    let shown = Memo::new(move |_| (state.project_id.get(), state.projects.with(Vec::len)));
    // Keeps the current project in view when the bar scrolls.
    Effect::new(move |_| {
        shown.track();
        request_animation_frame(move || {
            let Some(nav) = nav.try_get_untracked().flatten() else { return };
            let Ok(Some(current)) = nav.query_selector("[aria-current='true']") else { return };
            let options = web_sys::ScrollIntoViewOptions::new();
            options.set_block(web_sys::ScrollLogicalPosition::Nearest);
            options.set_inline(web_sys::ScrollLogicalPosition::Nearest);
            current.scroll_into_view_with_scroll_into_view_options(&options);
        });
    });
    view! {
        <div class="space-bar">
            <button
                type="button"
                node_ref=all
                class="bar-button all-projects-button"
                aria-label="All projects"
                title="All projects"
                aria-haspopup="dialog"
                aria-expanded=move || state.project_list.get().to_string()
                on:click=move |_| state.project_list.update(|open| *open = !*open)
            ><svg class="lane-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4h10M3 8h10M3 12h10" /></svg></button>
            <nav
                node_ref=nav
                aria-label="Projects"
                class:drop-end=move || is_target(state, DragList::Projects, None)
                on:dragover=move |event| aim_at_list(state, DragList::Projects, &event)
                on:dragleave=move |event| leave_list(state, &event)
                on:drop=move |event| finish_drag(state, &event)
            >
                <super::liquid::LiquidLayer items=".space" selected="[aria-current=\"true\"]" />
                <For
                    each=move || state.projects.get()
                    key=|project| {
                        (project.id.clone(), project.name.clone(), project.key.clone(), project.color.clone(), project.icon.clone())
                    }
                    children=move |project: Project| view! { <SpaceButton project=project /> }
                />
            </nav>
            {move || state.is_admin().then(|| view! {
                <button
                    type="button"
                    class="bar-button"
                    aria-label="New project"
                    title="New project"
                    on:click=move |_| state.adding_project.set(true)
                ><svg class="lane-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v10M3 8h10" /></svg></button>
            })}
            <Show when=move || state.project_list.get()>
                <AllProjects button=all />
            </Show>
        </div>
    }
}

#[component]
fn SpaceButton(project: Project) -> impl IntoView {
    let state = expect_context::<State>();
    let id = project.id.clone();
    let current = {
        let id = id.clone();
        Memo::new(move |_| state.project_id.with(|current| current.as_deref() == Some(id.as_str())))
    };
    let (clicked, keyed, drag_id, over_id, marked_id) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
    let title = format!("{} ({})", project.name, project.key);
    view! {
        <div
            class="space"
            role="button"
            tabindex="0"
            aria-label=project.name
            title=title
            data-project-id=id
            aria-current=move || current.get().then_some("true")
            draggable=move || state.is_admin().then_some("true")
            class:drop-before=move || is_target(state, DragList::Projects, Some(&marked_id))
            on:click=move |_| state.switch_project(clicked.clone())
            on:keydown=move |event| if matches!(event.key().as_str(), "Enter" | " ") {
                event.prevent_default();
                state.switch_project(keyed.clone());
            }
            on:dragstart=move |event| start_drag(state, DragList::Projects, &drag_id, &event)
            on:dragend=move |_| state.reordering.set(None)
            on:dragover=move |event| {
                let order = state.project_order();
                let next = order.iter().position(|id| id == &over_id).and_then(|at| order.get(at + 1).cloned());
                aim_at_row(state, DragList::Projects, &over_id, next, &event);
            }
        >
            <ProjectIconView icon=project.icon color=project.color dot=true />
        </div>
    }
}

/// The buttons of the All projects list.
fn entries(panel: &web_sys::Element) -> Vec<web_sys::HtmlElement> {
    let Ok(found) = panel.query_selector_all("button") else { return Vec::new() };
    (0..found.length())
        .filter_map(|index| found.item(index))
        .filter_map(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        .collect()
}

/// Every project by name, above the bar.
#[component]
fn AllProjects(button: NodeRef<html::Button>) -> impl IntoView {
    let state = expect_context::<State>();
    let panel = NodeRef::<html::Div>::new();
    let position = RwSignal::new((8.0, 8.0));
    let popup_origin = RwSignal::new(String::new());
    // Places the list once it has a size.
    Effect::new(move |_| {
        if panel.get().is_none() {
            return;
        }
        request_animation_frame(move || {
            let (Some(panel), Some(button), Some(window)) =
                (panel.try_get_untracked().flatten(), button.try_get_untracked().flatten(), web_sys::window())
            else {
                return;
            };
            let rect = button.get_bounding_client_rect();
            let below = Rect { left: rect.left(), top: rect.top(), width: rect.width(), height: rect.height() };
            let width = window.inner_width().ok().and_then(|value| value.as_f64()).unwrap_or_default();
            let height = window.inner_height().ok().and_then(|value| value.as_f64()).unwrap_or_default();
            let size = (f64::from(panel.offset_width()), f64::from(panel.offset_height()));
            let placed = place(Anchor::Below(below), size, (width, height));
            position.try_set(placed);
            popup_origin.try_set(origin_css(origin(Anchor::Below(below), placed, size)));
            if let Some(first) = entries(&panel).first() {
                let _ = first.focus();
            }
        });
    });
    let outside = window_event_listener(ev::pointerdown, move |event| {
        let target = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok());
        // The bar button closes the list itself.
        let inside =
            target.is_some_and(|target| target.closest(".all-projects, .all-projects-button").ok().flatten().is_some());
        if !inside {
            state.project_list.set(false);
        }
    });
    let resized = window_event_listener(ev::resize, move |_| state.project_list.set(false));
    on_cleanup(move || {
        outside.remove();
        resized.remove();
    });
    let keydown = move |event: web_sys::KeyboardEvent| {
        let direction = match event.key().as_str() {
            "ArrowDown" => Step::Next,
            "ArrowUp" => Step::Previous,
            _ => return,
        };
        // Alt+Shift+Arrow is the project switch.
        if event.alt_key() {
            return;
        }
        event.prevent_default();
        let Some(panel) = panel.get_untracked() else { return };
        let entries = entries(&panel);
        let active =
            web_sys::window().and_then(|window| window.document()).and_then(|document| document.active_element());
        let current = active.and_then(|active| entries.iter().position(|entry| entry.is_same_node(Some(&active))));
        if let Some(index) = step(&vec![true; entries.len()], current, direction) {
            let _ = entries[index].focus();
        }
    };
    view! {
        <div
            node_ref=panel
            class="all-projects"
            role="dialog"
            aria-label="All projects"
            style:left=move || format!("{}px", position.get().0)
            style:top=move || format!("{}px", position.get().1)
            style:--popup-origin=move || Some(popup_origin.get()).filter(|value| !value.is_empty())
            on:keydown=keydown
        >
            <For
                each=move || state.projects.get()
                key=|project| {
                    (project.id.clone(), project.name.clone(), project.key.clone(), project.color.clone(), project.icon.clone())
                }
                children=move |project: Project| {
                    let id = project.id.clone();
                    let current = {
                        let id = id.clone();
                        move || state.project_id.with(|current| current.as_deref() == Some(id.as_str())).then_some("true")
                    };
                    view! {
                        <button
                            type="button"
                            class="all-project"
                            aria-current=current
                            title=project.name.clone()
                            on:click=move |_| {
                                state.project_list.set(false);
                                state.switch_project(id.clone());
                            }
                        >
                            <ProjectIconView icon=project.icon color=project.color />
                            <span class="row-name">{project.name.clone()}</span>
                            <span class="project-key">{project.key}</span>
                        </button>
                    }
                }
            />
        </div>
    }
}

fn create_project(state: State, name: &str) {
    let name = name.trim();
    if !name.is_empty() {
        state.change("create_project", json!({ "name": name }), move |project| state.open_new_project(&project));
    }
}

/// The new project's name field, above the bar.
#[component]
pub fn NewProjectField() -> impl IntoView {
    let state = expect_context::<State>();
    let node = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = node.get() {
            let _ = input.focus();
        }
    });
    view! {
        {move || state.adding_project.get().then(|| view! {
            <input
                node_ref=node
                class="new-project"
                aria-label="Project name"
                placeholder="Project name"
                on:keydown=move |event| match event.key().as_str() {
                    "Enter" => {
                        let name = event_target_value(&event);
                        state.adding_project.set(false);
                        create_project(state, &name);
                    }
                    "Escape" => {
                        event.stop_propagation();
                        state.adding_project.set(false);
                    }
                    _ => {}
                }
                on:blur=move |_| state.adding_project.set(false)
            />
        })}
    }
}

/// Downloads the project as `<KEY>.json`.
pub fn export_project(state: State, project_id: String) {
    let file = format!("{}.json", state.project_key(&project_id));
    spawn_local(async move {
        match api::call::<String>("export_project_json", json!({ "project_id": project_id })).await {
            Ok(text) => {
                if download(&file, &text).is_err() {
                    state.notify(format!("Couldn't download {file}"));
                }
            }
            Err(error) => state.report(error),
        }
    });
}

fn download(name: &str, text: &str) -> Result<(), JsValue> {
    let parts = js_sys::Array::of1(&JsValue::from_str(text));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("application/json");
    let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;
    let document = web_sys::window().and_then(|window| window.document()).ok_or(JsValue::NULL)?;
    let anchor: web_sys::HtmlAnchorElement = document.create_element("a")?.dyn_into().map_err(JsValue::from)?;
    anchor.set_href(&url);
    anchor.set_download(name);
    let body = document.body().ok_or(JsValue::NULL)?;
    body.append_child(&anchor)?;
    anchor.click();
    body.remove_child(&anchor)?;
    web_sys::Url::revoke_object_url(&url)
}

/// A horizontal two-finger swipe over the sidebar switches projects. The listener goes on the
/// element itself: one on the window is passive, and could not stop the browser's own swipe.
pub fn listen_for_swipes(state: State, sidebar: NodeRef<html::Aside>) {
    let swipe = StoredValue::new(Swipe::default());
    Effect::new(move |_| {
        let Some(element) = sidebar.get() else { return };
        let listener = Closure::<dyn FnMut(web_sys::WheelEvent)>::new(move |event: web_sys::WheelEvent| {
            let target = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok());
            // The bar and the list scroll by themselves.
            let scrolls =
                target.is_some_and(|target| target.closest(".space-bar nav, .all-projects").ok().flatten().is_some());
            if scrolls {
                return;
            }
            if !state.shows_untracked(Feature::Swipes) {
                return;
            }
            let (dx, dy) = (event.delta_x(), event.delta_y());
            let now = js_sys::Date::now();
            let direction = swipe.try_update_value(|swipe| swipe.wheel(dx, dy, now)).flatten();
            if let Some(direction) = direction {
                event.prevent_default();
                state.step_project(direction);
            }
        });
        if element.add_event_listener_with_callback("wheel", listener.as_ref().unchecked_ref()).is_ok() {
            // The sidebar lasts as long as the page.
            listener.forget();
        }
    });
}

/// The parts of the page that slide in when the project changes.
fn sliding_elements() -> Vec<web_sys::HtmlElement> {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else { return Vec::new() };
    let Ok(found) = document.query_selector_all(".space-area, main.page") else { return Vec::new() };
    (0..found.length())
        .filter_map(|index| found.item(index))
        .filter_map(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        .collect()
}

/// Plays the slide when `state.slide` changes, and at no other time.
pub fn drive_slide(state: State) {
    Effect::new(move |_| {
        let Some((direction, generation)) = state.slide.get() else { return };
        let class = match direction {
            Direction::Next => "slide-next",
            Direction::Previous => "slide-previous",
        };
        for element in sliding_elements() {
            let classes = element.class_list();
            let _ = classes.remove_2("slide-next", "slide-previous");
            // Forces a reflow, so the animation starts again on a quick second switch.
            let _ = element.offset_width();
            let _ = classes.add_1(class);
        }
        set_timeout(
            move || {
                // A later switch removes its own class.
                if state.slide.try_get_untracked().flatten().is_some_and(|(_, latest)| latest == generation) {
                    for element in sliding_elements() {
                        let _ = element.class_list().remove_2("slide-next", "slide-previous");
                    }
                }
            },
            Duration::from_millis(SLIDE_MILLISECONDS.max(u64::from(spring::duration_ms(spring::SHEET))) + 50),
        );
    });
}
