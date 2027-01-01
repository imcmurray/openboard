//! 🗂️ The board (lanes of cards you drag between) and the list.

use leptos::html;
use leptos::prelude::*;
use serde_json::json;

use super::board_menus::open_menu;
use super::sort::show_hint;
use super::{MenuKind, State, today};
use std::collections::{HashMap, HashSet};

use crate::board::{
    Column, LabelDisplay, RowKey, Target, apply_move, assignee_rows, collapsed_label_text, columns, drop_index,
    is_noop, label_display, matches, module_rows, priority_rows, stored_target,
};
use crate::cues::{
    DueState, assigned_freshness, assigned_title, due_state, freshness, is_due_soon, new_title, stale_days,
};
use crate::display::{Density, Display, DoneLanes, Rows, done_cutoff, hidden_text, split_done};
use crate::glyphs::{self, PriorityGlyph, StatusGlyph};
use crate::level::Feature;
use crate::menu::{Anchor, Rect};
use crate::model::{Kind, Label, Priority, Status, Task};
use crate::sort::{Sort, sorted};
use crate::spaces::in_scope;
use crate::team::initials;

/// The lanes as the filters and Display leave them, in the shown sort, each with how many finished
/// tasks the Done window hides.
fn visible_columns(state: State) -> Vec<(Column, usize)> {
    let key = state.project().map(|project| project.key).unwrap_or_default();
    let filter = state.filter.get();
    // Without Filters in this view, none apply (an admin's preview leaves theirs in place).
    let filtering = state.shows(Feature::Filters);
    let mine = (filtering && state.only_mine.get()).then(|| state.my_name());
    let scope = state.scope.get().filter(|_| filtering);
    let filters = if filtering { state.filters.get() } else { Default::default() };
    let display = state.shown_display();
    let types = state.device_types();
    let tasks: Vec<Task> = state.tasks.with(|tasks| {
        tasks
            .iter()
            .filter(|task| matches(task, &key, &filter))
            .filter(|task| mine.as_ref().is_none_or(|name| &task.data.assignee == name))
            .filter(|task| in_scope(task, scope.as_ref()))
            .filter(|task| filters.matches(task))
            .filter(|task| filters.matches_device(task, &types))
            .cloned()
            .collect()
    });
    let cutoff = done_cutoff(display.done_window, js_sys::Date::now() as i64);
    let sort = state.shown_sort();
    // Read only when it matters, so other sorts don't redraw as change times arrive.
    let activity = if sort == Sort::Updated { state.activity.get() } else { HashMap::new() };
    state
        .lanes
        .with(|lanes| columns(lanes, &tasks))
        .into_iter()
        .filter(|column| display.show_backlog || column.lane.status != Status::Backlog)
        .filter(|column| display.done_lanes != DoneLanes::Hidden || column.lane.status != Status::Done)
        .map(|Column { lane, tasks }| {
            let cutoff = cutoff.filter(|_| lane.status == Status::Done);
            let (tasks, hidden) = split_done(tasks, cutoff);
            let tasks = sorted(tasks, sort, lane.status, &activity);
            (Column { lane, tasks }, hidden)
        })
        .collect()
}

fn compact(state: State) -> bool {
    state.shown_display().density == Density::Compact
}

/// Whether the cards are in an order other than the stored one.
fn is_sorted(state: State) -> bool {
    untrack(|| state.shown_sort()) != Sort::Manual
}

/// Points a drag at `target`, or at nothing when dropping there would leave the card where it is
/// (so no gap opens next to the card being dragged). While sorted, only its lane and row count.
fn aim(state: State, target: Target) {
    let Some(dragged) = state.dragging.get_untracked() else { return };
    let target = if is_sorted(state) {
        state.tasks.with_untracked(|tasks| stored_target(tasks, &dragged, &target))
    } else {
        target
    };
    let aimed = (!state.tasks.with_untracked(|tasks| is_noop(tasks, &dragged, &target))).then_some(target);
    if state.drop_target.with_untracked(|current| *current != aimed) {
        state.drop_target.set(aimed);
    }
}

/// Moves the dropped card at once, then tells the server. `pointer` is where it was let go, so the
/// card can glide from there into its place.
fn finish_drop(state: State, pointer: (f64, f64)) {
    let dragged = state.dragging.get_untracked();
    let target = state.drop_target.get_untracked();
    state.dragging.set(None);
    state.drop_target.set(None);
    let Some(dragged) = dragged else { return };
    let Some(target) = target else {
        // Sorted, a drop in the card's own place in the board does nothing, which needs saying.
        if is_sorted(state) {
            show_hint(state);
        }
        return;
    };
    let lane_tasks: Vec<Task> = state.tasks.with_untracked(|tasks| {
        let mut lane: Vec<Task> = tasks.iter().filter(|task| task.data.lane_id == target.lane_id).cloned().collect();
        lane.sort_by_key(|task| task.data.sort_order);
        lane
    });
    let index = drop_index(&lane_tasks, &dragged, target.before.as_deref());
    // With rows, a drop in a row with another value sets that value as well.
    let row_call = target.row.as_ref().and_then(|row| {
        state.tasks.with_untracked(|tasks| {
            let task = tasks.iter().find(|task| task.data.id == dragged)?;
            (!row.holds(task)).then(|| row.server_call(task))
        })
    });
    let place = Target { row: None, ..target.clone() };
    let moves = !state.tasks.with_untracked(|tasks| is_noop(tasks, &dragged, &place));
    let Some(moved) = state
        .lanes
        .with_untracked(|lanes| state.tasks.with_untracked(|tasks| apply_move(tasks, lanes, &dragged, &target)))
    else {
        return;
    };
    let mut first = motion::card_positions();
    let (grab_x, grab_y) = state.grab.get_untracked();
    first.insert(dragged.clone(), (pointer.0 - grab_x, pointer.1 - grab_y));
    state.settle_until.set(js_sys::Date::now() + motion::GLIDE_MILLISECONDS);
    // So that under Recently updated the card goes straight to its place; the reload brings the
    // server's time.
    if is_sorted(state) {
        state.activity.update(|activity| {
            activity.insert(dragged.clone(), js_sys::Date::now() as i64);
        });
    }
    state.tasks.set(moved);
    motion::glide(first);
    let set_row = move || {
        if let Some((method, arguments)) = row_call {
            state.change(method, arguments, |_| {});
        }
    };
    if moves {
        state.change("move_task", json!({ "id": dragged, "lane_id": target.lane_id, "index": index }), move |_| {
            set_row()
        });
    } else {
        set_row();
    }
}

#[component]
pub fn Board() -> impl IntoView {
    let state = expect_context::<State>();
    // Collapsed Done lanes opened, and rows closed, on this visit.
    let opened = RwSignal::new(HashSet::<String>::new());
    let closed_rows = RwSignal::new(HashSet::<String>::new());
    let rows_on = move || state.shown_display().rows != Rows::None;
    let lanes = move |columns: Vec<(Column, usize)>, row: Option<RowKey>| {
        let display = state.shown_display();
        columns
            .into_iter()
            .map(|(column, hidden)| {
                let collapsed = display.done_lanes == DoneLanes::Collapsed
                    && column.lane.status == Status::Done
                    && !opened.with(|opened| opened.contains(&column.lane.id));
                view! { <Lane column=column hidden=hidden row=row.clone() collapsed=collapsed opened=opened /> }
            })
            .collect_view()
    };
    view! {
        <div class="board" class:compact=move || compact(state) class:rows=rows_on>
            {move || {
                let columns = visible_columns(state);
                let display = state.shown_display();
                let keys: Vec<RowKey> = match display.rows {
                    Rows::None => return lanes(columns, None).into_any(),
                    Rows::Assignee => {
                        let tasks: Vec<Task> = columns.iter().flat_map(|(column, _)| column.tasks.clone()).collect();
                        let people: Vec<String> = state.project_id.get().map(|project_id| {
                            state.people.with(|people| state.team.with(|team| {
                                crate::org::on_project(people, &project_id, team).into_iter().map(|person| person.name.clone()).collect()
                            }))
                        }).unwrap_or_default();
                        assignee_rows(&tasks, &people).into_iter().map(RowKey::Assignee).collect()
                    }
                    Rows::Module => state.modules.with(|modules| module_rows(modules)).into_iter().map(RowKey::Module).collect(),
                    Rows::Priority => priority_rows().into_iter().map(RowKey::Priority).collect(),
                };
                let module_ids: Vec<String> = state.modules.with(|modules| modules.iter().map(|module| module.id.clone()).collect());
                keys.into_iter().map(|row| {
                    let row_columns: Vec<(Column, usize)> = columns.iter().map(|(column, _)| {
                        let tasks = column.tasks.iter().filter(|task| in_row(&row, task, &module_ids)).cloned().collect();
                        (Column { lane: column.lane.clone(), tasks }, 0)
                    }).collect();
                    let count: usize = row_columns.iter().map(|(column, _)| column.tasks.len()).sum();
                    let folded = row.key();
                    let toggled = folded.clone();
                    let open = !closed_rows.with(|closed| closed.contains(&folded));
                    let (title, lead) = row_header(state, &row);
                    let label = title.clone();
                    view! {
                        <section class="board-row" class:closed=!open aria-label=label>
                            <button
                                type="button"
                                class="board-row-header"
                                aria-expanded=open.to_string()
                                on:click=move |_| closed_rows.update(|closed| {
                                    if !closed.remove(&toggled) {
                                        closed.insert(toggled.clone());
                                    }
                                })
                            >
                                <span class="board-row-caret" aria-hidden="true">{if open { "▾" } else { "▸" }}</span>
                                {lead}
                                <span class="board-row-name">{title}</span>
                                <span class="count">{count}</span>
                            </button>
                            {open.then(|| view! { <div class="board-row-lanes">{lanes(row_columns, Some(row.clone()))}</div> })}
                        </section>
                    }
                }).collect_view().into_any()
            }}
            // Outside the closure above, so a board redraw leaves a half-typed name alone.
            {move || (state.is_admin() && !rows_on()).then(|| view! { <AddLane /> })}
        </div>
    }
}

/// Whether `task` belongs in `row`. The "No module" row also takes a card whose module isn't loaded.
fn in_row(row: &RowKey, task: &Task, module_ids: &[String]) -> bool {
    match row {
        RowKey::Module(None) => task.data.module_id.as_ref().is_none_or(|id| !module_ids.contains(id)),
        _ => row.holds(task),
    }
}

/// A row's title, and what leads it: the person's avatar, the module glyph, or the priority icon.
fn row_header(state: State, row: &RowKey) -> (String, AnyView) {
    match row {
        RowKey::Assignee(name) => {
            let title = if name.is_empty() { "Unassigned".to_string() } else { name.clone() };
            let lead = (!name.is_empty()).then(|| view! { <Avatar name=name.clone() /> }).into_any();
            (title, lead)
        }
        RowKey::Module(Some(id)) => {
            let name = state
                .modules
                .with(|modules| modules.iter().find(|module| &module.id == id).map(|module| module.name.clone()))
                .unwrap_or_default();
            (name, view! { <ModuleGlyph /> }.into_any())
        }
        RowKey::Module(None) => ("No module".to_string(), ().into_any()),
        RowKey::Priority(priority) => {
            (priority.title().to_string(), view! { <PriorityIcon priority=*priority /> }.into_any())
        }
    }
}

/// The element matching `selector` that an event happened on or in.
pub(super) fn event_element(event: &web_sys::Event, selector: &str) -> Option<web_sys::Element> {
    event_target::<web_sys::Element>(event).closest(selector).ok().flatten()
}

/// A point just inside `element`, for a menu opened from the keyboard.
pub(super) fn inside(element: &web_sys::Element) -> Anchor {
    let rect = element.get_bounding_client_rect();
    Anchor::Point { x: rect.left() + (rect.width() / 2.0).min(24.0), y: rect.top() + (rect.height() / 2.0).min(24.0) }
}

/// Where a `contextmenu` event opens a menu: at the pointer, or inside `element` when the keyboard
/// sent it.
pub(super) fn context_anchor(event: &web_sys::MouseEvent, element: &web_sys::Element) -> Anchor {
    match (event.client_x(), event.client_y()) {
        (0, 0) => inside(element),
        (x, y) => Anchor::Point { x: f64::from(x), y: f64::from(y) },
    }
}

fn open_card_menu(state: State, task_id: String, anchor: Anchor) {
    if state.dragging.get_untracked().is_none() {
        open_menu(state, MenuKind::Card(task_id), anchor);
    }
}

fn card_context_menu(state: State, task_id: String, event: &web_sys::MouseEvent) {
    event.prevent_default();
    event.stop_propagation();
    if let Some(card) = event_element(event, "[data-task-id]") {
        open_card_menu(state, task_id, context_anchor(event, &card));
    }
}

/// Opens the card menu on Shift+F10 or the ContextMenu key.
fn card_menu_key(state: State, task_id: String, event: &web_sys::KeyboardEvent) {
    let key = event.key();
    if key != "ContextMenu" && !(key == "F10" && event.shift_key()) {
        return;
    }
    event.prevent_default();
    if let Some(card) = event_element(event, "[data-task-id]") {
        open_card_menu(state, task_id, inside(&card));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AddAt {
    Top,
    Bottom,
}

#[component]
fn Lane(
    column: Column,
    hidden: usize,
    /// The row this lane sits in, when the board is grouped into rows.
    row: Option<RowKey>,
    /// A Done lane drawn as a narrow strip, which opens on a click.
    collapsed: bool,
    opened: RwSignal<HashSet<String>>,
) -> impl IntoView {
    let state = expect_context::<State>();
    if collapsed {
        return collapsed_lane(state, column, row, opened).into_any();
    }
    let window = untrack(|| state.shown_display()).done_window;
    let lane_id = column.lane.id.clone();
    let (over_lane, aim_lane, cards_lane, add_lane, end_lane) =
        (lane_id.clone(), lane_id.clone(), lane_id.clone(), lane_id.clone(), lane_id.clone());
    let count = column.tasks.len();
    let key = state.project().map(|project| project.key).unwrap_or_default();
    let next_ids: Vec<Option<String>> =
        column.tasks.iter().skip(1).map(|task| Some(task.data.id.clone())).chain([None]).collect();
    let adding = RwSignal::new(None::<AddAt>);
    let (top_lane, name) = (lane_id.clone(), column.lane.name.clone());
    let status = column.lane.status;
    view! {
        <section
            class=format!("lane {}", column.lane.status.css_class())
            class:over={
                let row = row.clone();
                move || state.drop_target.with(|target| target.as_ref().is_some_and(|target| target.lane_id == over_lane && target.row == row))
            }
            on:dragover={
                let row = row.clone();
                move |event| {
                    event.prevent_default();
                    aim(state, Target::new(aim_lane.clone(), None, row.clone()));
                }
            }
            on:drop=move |event| {
                event.prevent_default();
                finish_drop(state, (f64::from(event.client_x()), f64::from(event.client_y())));
            }
        >
            <LaneHeader lane_id=top_lane.clone() name=name status=status count=count adding=adding />
            <AddField lane_id=top_lane adding=adding place=AddAt::Top row=row.clone() />
            <div
                class="cards"
                on:dragover={
                    let row = row.clone();
                    move |event| {
                        event.prevent_default();
                        event.stop_propagation();
                        let here = Target::new(cards_lane.clone(), None, row.clone());
                        let elsewhere = state.drop_target.with_untracked(|target| {
                            target.as_ref().is_none_or(|target| target.lane_id != here.lane_id || target.row != here.row)
                        });
                        if elsewhere {
                            aim(state, here);
                        }
                    }
                }
            >
                {column.tasks.into_iter().zip(next_ids).map(|(task, next_id)| {
                    let lane_id = lane_id.clone();
                    view! {
                        <Slot lane_id=lane_id.clone() before=Some(task.data.id.clone()) row=row.clone() />
                        <Card task=task project_key=key.clone() lane_id=lane_id next_id=next_id row=row.clone() />
                    }
                }).collect_view()}
                <Slot lane_id=end_lane before=None row=row.clone() />
            </div>
            {(hidden > 0).then(|| view! { <p class="older-hidden">{hidden_text(hidden, window)}</p> })}
            <AddField lane_id=add_lane adding=adding place=AddAt::Bottom row=row.clone() />
        </section>
    }
    .into_any()
}

/// A Done lane as a narrow strip with its name and count. Cards dropped on it go to the lane; a
/// click opens it for this visit.
fn collapsed_lane(state: State, column: Column, row: Option<RowKey>, opened: RwSignal<HashSet<String>>) -> AnyView {
    let lane_id = column.lane.id.clone();
    let (over_lane, aim_lane) = (lane_id.clone(), lane_id.clone());
    let over_row = row.clone();
    let name = column.lane.name.clone();
    let count = column.tasks.len();
    view! {
        <section
            class=format!("lane collapsed {}", column.lane.status.css_class())
            class:over=move || state.drop_target.with(|target| target.as_ref().is_some_and(|target| target.lane_id == over_lane && target.row == over_row))
            on:dragover=move |event| {
                event.prevent_default();
                aim(state, Target::new(aim_lane.clone(), None, row.clone()));
            }
            on:drop=move |event| {
                event.prevent_default();
                finish_drop(state, (f64::from(event.client_x()), f64::from(event.client_y())));
            }
        >
            <button
                type="button"
                class="lane-strip"
                title=format!("Open {name}")
                aria-label=format!("Open {name}, {count} items")
                on:click=move |_| opened.update(|opened| { opened.insert(lane_id.clone()); })
            >
                <StatusIcon status=column.lane.status />
                <span class="strip-name">{name.clone()}</span>
                <span class="count">{count}</span>
            </button>
        </section>
    }
    .into_any()
}

/// The lane's status icon, name, and count, with "+" for everyone and the lane menu for admins.
#[component]
fn LaneHeader(
    lane_id: String,
    name: String,
    status: Status,
    count: usize,
    adding: RwSignal<Option<AddAt>>,
) -> impl IntoView {
    let state = expect_context::<State>();
    let renaming = {
        let id = lane_id.clone();
        Memo::new(move |_| state.renaming_lane.with(|renaming| renaming.as_deref() == Some(id.as_str())))
    };
    let add_label = format!("Add a task to {name}");
    let (context_id, options_id) = (lane_id.clone(), lane_id);
    view! {
        <header
            class="lane-header"
            on:contextmenu=move |event| {
                // Members, and the name field, keep the browser's own menu.
                if !state.is_admin() || event_element(&event, "input").is_some() {
                    return;
                }
                event.prevent_default();
                if let Some(header) = event_element(&event, ".lane-header") {
                    open_menu(state, MenuKind::Lane(context_id.clone()), context_anchor(&event, &header));
                }
            }
        >
            <StatusIcon status=status />
            {
                let id = options_id.clone();
                move || if renaming.get() {
                    view! { <RenameLane lane_id=id.clone() name=name.clone() /> }.into_any()
                } else {
                    view! { <span class="lane-name" title=name.clone()>{name.clone()}</span> }.into_any()
                }
            }
            <span class="count">{count}</span>
            <span class="lane-actions">
                <button
                    type="button"
                    class="lane-button"
                    aria-label=add_label.clone()
                    title=add_label
                    on:click=move |_| adding.set(Some(AddAt::Top))
                ><svg class="lane-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v10M3 8h10" /></svg></button>
                {move || state.is_admin().then(|| {
                    let (id, expanded_id) = (options_id.clone(), options_id.clone());
                    view! {
                        <button
                            type="button"
                            class="lane-button"
                            aria-label="Lane options"
                            title="Lane options"
                            aria-haspopup="menu"
                            aria-expanded=move || state.menu.with(|menu| {
                                menu.as_ref().is_some_and(|open| open.kind == MenuKind::Lane(expanded_id.clone()))
                            }).to_string()
                            data-lane-options=options_id.clone()
                            on:click=move |event| {
                                let kind = MenuKind::Lane(id.clone());
                                if state.menu.with_untracked(|menu| menu.as_ref().is_some_and(|open| open.kind == kind)) {
                                    state.menu.set(None);
                                } else if let Some(button) = event_element(&event, "button") {
                                    let rect = button.get_bounding_client_rect();
                                    let below = Rect { left: rect.left(), top: rect.top(), width: rect.width(), height: rect.height() };
                                    open_menu(state, kind, Anchor::Below(below));
                                }
                            }
                        ><svg class="lane-icon" viewBox="0 0 16 16" aria-hidden="true"><circle cx="3.5" cy="8" r="1.3" /><circle cx="8" cy="8" r="1.3" /><circle cx="12.5" cy="8" r="1.3" /></svg></button>
                    }
                })}
            </span>
        </header>
    }
}

/// The lane's name as a field: Enter saves, Escape or leaving it doesn't.
#[component]
fn RenameLane(lane_id: String, name: String) -> impl IntoView {
    let state = expect_context::<State>();
    let node = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = node.get() {
            let _ = input.focus();
            input.select();
        }
    });
    let blurred_id = lane_id.clone();
    view! {
        <input
            node_ref=node
            class="lane-rename"
            aria-label="Lane name"
            value=name.clone()
            on:keydown=move |event| {
                let key = event.key();
                if key != "Enter" && key != "Escape" {
                    return;
                }
                event.stop_propagation();
                let typed = event_target_value(&event).trim().to_string();
                state.renaming_lane.set(None);
                if key == "Enter" && !typed.is_empty() && typed != name {
                    state.change("rename_lane", json!({ "id": lane_id, "name": typed }), |_| {});
                }
            }
            on:blur=move |_| {
                if state.renaming_lane.with_untracked(|renaming| renaming.as_ref() == Some(&blurred_id)) {
                    state.renaming_lane.set(None);
                }
            }
        />
    }
}

/// The round button after the last lane, which turns into the new lane's name field.
#[component]
fn AddLane() -> impl IntoView {
    let state = expect_context::<State>();
    let adding = RwSignal::new(false);
    let node = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = node.get() {
            let _ = input.focus();
        }
    });
    let create = move |name: String| {
        adding.set(false);
        let name = name.trim();
        if let (false, Some(project_id)) = (name.is_empty(), state.project_id.get_untracked()) {
            let arguments = json!({ "project_id": project_id, "name": name, "status": "todo" });
            state.change("create_lane", arguments, |_| {});
        }
    };
    view! {
        {move || if adding.get() {
            view! {
                <input
                    node_ref=node
                    class="new-lane"
                    aria-label="New lane name"
                    placeholder="Lane name"
                    on:keydown=move |event| match event.key().as_str() {
                        "Enter" => create(event_target_value(&event)),
                        "Escape" => {
                            event.stop_propagation();
                            adding.set(false);
                        }
                        _ => {}
                    }
                    on:blur=move |_| adding.set(false)
                />
            }.into_any()
        } else {
            view! {
                <button type="button" class="add-lane" aria-label="Add lane" title="Add lane" on:click=move |_| adding.set(true)>
                    <svg class="lane-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v10M3 8h10" /></svg>
                </button>
            }.into_any()
        }}
    }
}

/// The gap that opens where a dragged card would land, as tall as the card.
#[component]
fn Slot(lane_id: String, before: Option<String>, row: Option<RowKey>) -> impl IntoView {
    let state = expect_context::<State>();
    let here = Target::new(lane_id, before, row);
    // Sorted, a gap would point at the wrong place, so the lane's outline alone shows the target.
    let open =
        move || state.shown_sort() == Sort::Manual && state.drop_target.with(|target| target.as_ref() == Some(&here));
    let height = {
        let open = open.clone();
        move || if open() { format!("{}px", state.drag_height.get()) } else { "0px".to_string() }
    };
    view! {
        <div
            class="drop-slot"
            class:open=open
            style:height=height
            aria-hidden="true"
            on:dragover=|event| {
                event.prevent_default();
                event.stop_propagation();
            }
        ></div>
    }
}

/// How new the task is to its project (0–1, see `cues::freshness`) and the hover text saying so; None
/// when it isn't new, or Display's Highlight new items is off. Reads the clock, so it fades as it goes.
pub(super) fn new_highlight(state: State, task_id: &str) -> Option<(f64, String)> {
    if !state.shown_display().highlight_new {
        return None;
    }
    let now = state.minute.get();
    let me = state.my_name();
    let arrived = state.arrivals.with(|arrivals| {
        let arrival = arrivals.get(task_id)?;
        freshness(Some(arrival), &me, now).map(|fresh| (fresh, new_title(arrival, now)))
    });
    let assigned = state.assignments.with(|assignments| {
        let assignment = assignments.get(task_id)?;
        assigned_freshness(Some(assignment), &me, now).map(|fresh| (fresh, assigned_title(assignment, now)))
    });
    // The fresher of the two says why it glows.
    match (arrived, assigned) {
        (Some(arrived), Some(assigned)) => Some(if assigned.0 >= arrived.0 { assigned } else { arrived }),
        (arrived, assigned) => arrived.or(assigned),
    }
}

/// `style` for a card or row: its `--fresh` value when it is new.
pub(super) fn fresh_style(state: State, task_id: &str) -> Option<String> {
    new_highlight(state, task_id).map(|(fresh, _)| format!("--fresh: {fresh:.3}"))
}

#[component]
fn Card(
    task: Task,
    project_key: String,
    lane_id: String,
    next_id: Option<String>,
    row: Option<RowKey>,
) -> impl IntoView {
    let state = expect_context::<State>();
    let id = task.data.id.clone();
    let node = NodeRef::<html::Article>::new();
    let (drag_id, aim_id, open_id, selected_id, dragging_id) =
        (id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
    let (context_id, key_id) = (id.clone(), id.clone());
    let (fresh_id, title_id) = (id.clone(), id.clone());
    let fresh = Memo::new(move |_| fresh_style(state, &fresh_id));
    view! {
        <article
            node_ref=node
            class="card"
            data-task-id=id
            class:fresh=move || fresh.with(Option::is_some)
            style=move || fresh.get()
            title=move || new_highlight(state, &title_id).map(|(_, title)| title)
            draggable="true"
            tabindex="0"
            class:selected=move || state.selected.get().as_deref() == Some(selected_id.as_str())
            class:dragging=move || state.dragging.get().as_deref() == Some(dragging_id.as_str())
            on:dragstart=move |event| {
                if let Some(transfer) = event.data_transfer() {
                    let _ = transfer.set_data("text/plain", &drag_id);
                    transfer.set_effect_allowed("move");
                }
                if let Some(card) = node.get_untracked() {
                    let rect = card.get_bounding_client_rect();
                    state.drag_height.set(rect.height());
                    state.grab.set((f64::from(event.client_x()) - rect.left(), f64::from(event.client_y()) - rect.top()));
                }
                state.drop_target.set(None);
                state.dragging.set(Some(drag_id.clone()));
            }
            on:dragend=move |_| {
                state.dragging.set(None);
                state.drop_target.set(None);
            }
            on:dragover=move |event| {
                event.prevent_default();
                event.stop_propagation();
                let Some(card) = node.get_untracked() else { return };
                let rect = card.get_bounding_client_rect();
                let upper_half = f64::from(event.client_y()) < rect.top() + rect.height() / 2.0;
                let before = if upper_half { Some(aim_id.clone()) } else { next_id.clone() };
                aim(state, Target::new(lane_id.clone(), before, row.clone()));
            }
            on:click={
                let open_id = open_id.clone();
                move |_| state.selected.set(Some(open_id.clone()))
            }
            // Ctrl/Cmd+Enter marks the open item Done, so it must not open this card first.
            on:keydown=move |event| if event.key() == "Enter" && !event.ctrl_key() && !event.meta_key() {
                state.selected.set(Some(open_id.clone()));
            } else {
                card_menu_key(state, key_id.clone(), &event);
            }
            on:contextmenu=move |event| card_context_menu(state, context_id.clone(), &event)
        >
            <TaskSummary task=task project_key=project_key apply_display=true />
        </article>
    }
}

/// 🎞️ Cards glide from where they were to where they are after a move ("FLIP": measure first and
/// last positions, start each card at its old place, and let a transition take it home).
mod motion {
    use std::collections::HashMap;

    use leptos::prelude::request_animation_frame;
    use wasm_bindgen::JsCast;

    pub const GLIDE_MILLISECONDS: f64 = 260.0;

    fn cards() -> Vec<web_sys::HtmlElement> {
        let Some(document) = web_sys::window().and_then(|window| window.document()) else { return Vec::new() };
        let Ok(found) = document.query_selector_all(".board [data-task-id]") else { return Vec::new() };
        (0..found.length())
            .filter_map(|index| found.item(index))
            .filter_map(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
            .collect()
    }

    /// Where each card on the board is now, by task id.
    pub fn card_positions() -> HashMap<String, (f64, f64)> {
        cards()
            .into_iter()
            .filter_map(|card| {
                let rect = card.get_bounding_client_rect();
                card.get_attribute("data-task-id").map(|id| (id, (rect.left(), rect.top())))
            })
            .collect()
    }

    fn reduced_motion() -> bool {
        web_sys::window()
            .and_then(|window| window.match_media("(prefers-reduced-motion: reduce)").ok().flatten())
            .is_some_and(|query| query.matches())
    }

    /// After the board redraws, moves every card that changed place from its `first` position.
    pub fn glide(first: HashMap<String, (f64, f64)>) {
        if reduced_motion() {
            return;
        }
        request_animation_frame(move || {
            for card in cards() {
                let Some(id) = card.get_attribute("data-task-id") else { continue };
                let Some((was_left, was_top)) = first.get(&id) else { continue };
                let rect = card.get_bounding_client_rect();
                let (dx, dy) = (was_left - rect.left(), was_top - rect.top());
                if dx.abs() < 1.0 && dy.abs() < 1.0 {
                    continue;
                }
                let style = card.style();
                let _ = style.set_property("transition", "none");
                let _ = style.set_property("transform", &format!("translate({dx}px, {dy}px)"));
                let _ = card.offset_width();
                let _ = style.set_property(
                    "transition",
                    &format!("transform {GLIDE_MILLISECONDS}ms cubic-bezier(0.2, 0.8, 0.2, 1)"),
                );
                let _ = style.set_property("transform", "");
            }
        });
    }
}

/// A status as the Mac draws it, in the status color. Decorative: the name is always beside it.
#[component]
pub fn StatusIcon(status: Status) -> impl IntoView {
    let shape = match glyphs::status_glyph(status) {
        StatusGlyph::DashedCircle => {
            view! { <circle class="ring" cx="8" cy="8" r="6" stroke-dasharray="2.8 1.91" /> }.into_any()
        }
        StatusGlyph::Circle => view! { <circle class="ring" cx="8" cy="8" r="6" /> }.into_any(),
        StatusGlyph::HalfCircle => view! {
            <circle class="ring" cx="8" cy="8" r="6" />
            <path class="fill" d=glyphs::HALF_PATH />
        }
        .into_any(),
        StatusGlyph::CheckCircle => view! {
            <circle class="fill" cx="8" cy="8" r="7" />
            <path class="check" d=glyphs::CHECK_PATH />
        }
        .into_any(),
    };
    view! {
        <svg class=format!("status-icon status-{}", status.word()) viewBox="0 0 16 16" aria-hidden="true" focusable="false">
            {shape}
        </svg>
    }
}

/// A priority: a red "!" square for Urgent, else three rising bars.
#[component]
pub fn PriorityIcon(
    priority: Priority,
    /// The card's lane status; Done mutes the glyph. Row headers have none.
    #[prop(optional)]
    status: Option<Status>,
) -> impl IntoView {
    let class = match status {
        Some(status) => glyphs::priority_class(priority, status),
        None => glyphs::priority_class(priority, Status::Todo),
    };
    let shape = match glyphs::priority_glyph(priority) {
        PriorityGlyph::Urgent => view! {
            <rect class="on" x="1.5" y="1.5" width="13" height="13" rx="3" />
            <path class="mark" d=glyphs::URGENT_PATH />
        }
        .into_any(),
        PriorityGlyph::Bars { filled } => {
            let bar = |(number, x, y, height): (u8, &'static str, &'static str, &'static str)| {
                view! { <rect class:on={number <= filled} x=x y=y width="2.5" height=height rx="1" /> }
            };
            [(1, "2", "10", "4"), (2, "6.75", "6", "8"), (3, "11.5", "2", "12")].map(bar).collect_view().into_any()
        }
    };
    view! {
        <span
            class=class
            role="img"
            aria-label=priority.title()
            title=priority.title()
        >
            <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">{shape}</svg>
        </span>
    }
}

/// A work item type's icon, which carries the type's name.
#[component]
pub fn TypeIcon(kind: Kind) -> impl IntoView {
    view! {
        <svg class=format!("type-icon kind-{}", kind.word()) viewBox="0 0 16 16" role="img" aria-label=kind.title()>
            <title>{kind.title()}</title>
            <path d=glyphs::kind_path(kind) />
        </svg>
    }
}

/// The four squares that stand for a module.
#[component]
pub fn ModuleGlyph() -> impl IntoView {
    view! {
        <svg class="module-glyph" viewBox="0 0 16 16" aria-hidden="true"><path d=glyphs::MODULE_PATH /></svg>
    }
}

/// A bell, for an item with a reminder coming.
#[component]
pub fn BellGlyph() -> impl IntoView {
    view! {
        <svg class="bell-glyph" viewBox="0 0 16 16" aria-hidden="true"><path d=glyphs::BELL_PATH /></svg>
    }
}

/// A task's labels: each as a chip, or one chip for many.
fn label_chips(labels: Vec<Label>) -> AnyView {
    match label_display(labels.len()) {
        LabelDisplay::Each => labels
            .into_iter()
            .map(|label| view! { <span class=format!("chip label color-{}", label.color)>{label.name}</span> })
            .collect_view()
            .into_any(),
        LabelDisplay::Collapsed(count) => {
            let color = labels.first().map(|label| label.color.clone()).unwrap_or_default();
            let names: Vec<String> = labels.into_iter().map(|label| label.name).collect();
            view! {
                <span class=format!("chip label collapsed color-{color}") title=names.join(", ")>
                    {collapsed_label_text(count)}
                </span>
            }
            .into_any()
        }
    }
}

/// The parts a card and a list row share: type, id, title, priority, module, labels, due date,
/// agent.
#[component]
pub fn TaskSummary(
    task: Task,
    project_key: String,
    /// Leaves out the parts the Display menu turns off.
    #[prop(optional)]
    apply_display: bool,
) -> impl IntoView {
    let state = expect_context::<State>();
    // The board and list redraw when Display changes.
    let shown = if apply_display { untrack(|| state.shown_display()) } else { Display::default() };
    let details = state.shows_untracked(Feature::Details);
    let shown =
        Display { show_labels: shown.show_labels && details, show_module: shown.show_module && details, ..shown };
    let labels: Vec<Label> = task.data.label_ids.iter().filter_map(|id| state.label(id)).collect();
    let data = task.data.clone();
    let display_id = task.display_id(&project_key);
    let due_date = data.due_date.filter(|_| shown.show_due);
    let due = due_date.map(|due| match due_state(Some(&due), data.status, &today()) {
        DueState::Overdue => view! {
            <span class="chip due overdue" title=format!("Overdue: was due {due}")>{format!("Overdue {due}")}</span>
        }
        .into_any(),
        DueState::Today => view! { <span class="chip due today">"Due today"</span> }.into_any(),
        // The due date sort, on the board and the List, also marks what is due within the week.
        DueState::Plain | DueState::None
            if apply_display
                && untrack(|| state.shown_sort()) == Sort::DueDate
                && is_due_soon(Some(&due), data.status, &today()) =>
        {
            view! { <span class="chip due soon" title="Due within 7 days">{format!("Due {due}")}</span> }.into_any()
        }
        DueState::Plain | DueState::None => view! { <span class="chip due">{format!("Due {due}")}</span> }.into_any(),
    });
    // Reads the change times in its own closure, so the chip appears when they arrive.
    let stale = move || {
        let now = js_sys::Date::now() as i64;
        state.activity.with(|activity| stale_days(&task, activity, now)).map(|days| {
            view! { <span class="chip stale" title=format!("No change for {days} days")>{format!("stale {days} d")}</span> }
        })
    };
    let task_id = data.id.clone();
    let blocked = move || {
        state.blocked.with(|blocked| blocked.contains(&task_id)).then(|| {
            view! { <span class="chip blocked" title="Waiting on an open item that blocks it (see Links)">"Blocked"</span> }
        })
    };
    // A reminder that hasn't come yet, whatever Display and the level say.
    let reminder_task_id = data.id.clone();
    let reminder = move || {
        let pending =
            state.reminders.with(|reminders| crate::reminders::pending_for(reminders, &reminder_task_id).cloned())?;
        let title = format!("Reminder on {} for {}", pending.remind_on, pending.person);
        Some(view! {
            <span class="chip reminder" title=title>
                <BellGlyph />
                <span class="chip-text">{pending.remind_on}</span>
            </span>
        })
    };
    // Only the current project's modules are loaded; another project's task shows none.
    let module_id = data.module_id.clone();
    let module = move || {
        let id = module_id.as_deref().filter(|_| shown.show_module)?;
        let name = state
            .modules
            .with(|modules| modules.iter().find(|module| module.id == id).map(|module| module.name.clone()))?;
        Some(view! {
            <span class="chip module" title=format!("Module: {name}")>
                <ModuleGlyph />
                <span class="chip-text">{name.clone()}</span>
            </span>
        })
    };
    view! {
        <div class="card-top">
            <span class="card-id">
                {details.then(|| view! { <TypeIcon kind=data.kind /> })}
                {shown.show_id.then(|| view! { <span class="task-id">{display_id}</span> })}
            </span>
            <span class="card-signals">
                {shown.show_priority.then(|| view! { <PriorityIcon priority=data.priority status=data.status /> })}
                {(shown.show_assignee && !data.assignee.is_empty())
                    .then(|| view! { <Avatar name=data.assignee.clone() /> })}
            </span>
        </div>
        <div class="card-title">{data.title.clone()}</div>
        <div class="chips">
            {module}
            {shown.show_labels.then(|| label_chips(labels))}
            {blocked}
            {reminder}
            {due}
            {stale}
            {(!data.agent.is_empty() && !data.agent_session.is_empty()).then(|| view! {
                <span class="chip agent">{format!("{} · {}", data.agent, data.agent_session)}</span>
            })}
        </div>
    }
}

/// A person's initials in a circle, their name on hover.
#[component]
pub fn Avatar(name: String) -> impl IntoView {
    view! { <span class="avatar" title=name.clone() aria-label=format!("Assigned to {name}")>{initials(&name)}</span> }
}

/// A lane's new-task field, at the top (opened by the header's "+") or the bottom (by "+ Add item").
/// Both share `adding`, so a lane has one open at a time.
#[component]
fn AddField(
    lane_id: String,
    adding: RwSignal<Option<AddAt>>,
    place: AddAt,
    /// With rows, the row the new item goes in: it gets the row's value.
    row: Option<RowKey>,
) -> impl IntoView {
    let state = expect_context::<State>();
    let open = Memo::new(move |_| adding.get() == Some(place));
    let node = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = node.get() {
            let _ = input.focus();
        }
    });
    // Leaving one field must not close the other, and a redraw may already have dropped the signal.
    let close = move || {
        if adding.try_get_untracked() == Some(Some(place)) {
            adding.set(None);
        }
    };
    let create = move |title: String| {
        if title.trim().is_empty() {
            close();
            return;
        }
        let at_top = place == AddAt::Top;
        // A row at its default value (no assignee, module or priority) has nothing to set.
        let row = row.clone().filter(|row| match row {
            RowKey::Assignee(name) => !name.is_empty(),
            RowKey::Module(module) => module.is_some(),
            RowKey::Priority(priority) => *priority != Priority::None,
        });
        state.change(
            "create_task",
            json!({ "lane_id": lane_id.clone(), "title": title, "at_top": at_top }),
            move |created| {
                let created = serde_json::from_value::<Task>(created).ok();
                if let (Some(row), Some(created)) = (row, created) {
                    let (method, arguments) = row.server_call(&created);
                    state.change(method, arguments, |_| {});
                }
            },
        );
    };
    view! {
        {move || if open.get() {
            let create = create.clone();
            view! {
                <input
                    node_ref=node
                    class="add-task"
                    placeholder="Title, then Enter"
                    on:keydown=move |event| match event.key().as_str() {
                        "Enter" => {
                            create(event_target_value(&event));
                            event_target::<web_sys::HtmlInputElement>(&event).set_value("");
                        }
                        "Escape" => close(),
                        _ => {}
                    }
                    on:blur=move |_| close()
                />
            }.into_any()
        } else if place == AddAt::Bottom {
            view! {
                // Taking focus on press would close the top field and move this button before the click.
                <button class="add" on:mousedown=|event| event.prevent_default() on:click=move |_| adding.set(Some(AddAt::Bottom))>
                    "+ Add item"
                </button>
            }.into_any()
        } else {
            ().into_any()
        }}
    }
}

#[component]
pub fn List() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <div class="list" class:compact=move || compact(state)>
            {move || {
                let key = state.project().map(|project| project.key).unwrap_or_default();
                let columns: Vec<Column> = visible_columns(state).into_iter().map(|(column, _)| column).collect();
                if columns.iter().all(|column| column.tasks.is_empty()) {
                    return view! { <p class="empty">"No work items match."</p> }.into_any();
                }
                columns.into_iter().filter(|column| !column.tasks.is_empty()).map(|column| {
                    let key = key.clone();
                    view! {
                        <section class=format!("list-group {}", column.lane.status.css_class())>
                            <h2><StatusIcon status=column.lane.status />{column.lane.name.clone()}<span class="count">{column.tasks.len()}</span></h2>
                            {column.tasks.into_iter().map(|task| {
                                let id = task.data.id.clone();
                                let selected_id = id.clone();
                                let (row_id, context_id, key_id) = (id.clone(), id.clone(), id.clone());
                                let (fresh_id, title_id) = (id.clone(), id.clone());
                                let fresh = Memo::new(move |_| fresh_style(state, &fresh_id));
                                view! {
                                    <button
                                        class="row"
                                        data-task-id=row_id
                                        class:fresh=move || fresh.with(Option::is_some)
                                        style=move || fresh.get()
                                        title=move || new_highlight(state, &title_id).map(|(_, title)| title)
                                        class:selected=move || state.selected.get().as_deref() == Some(selected_id.as_str())
                                        on:click=move |_| state.selected.set(Some(id.clone()))
                                        on:keydown=move |event| card_menu_key(state, key_id.clone(), &event)
                                        on:contextmenu=move |event| card_context_menu(state, context_id.clone(), &event)
                                    >
                                        <TaskSummary task=task project_key=key.clone() apply_display=true />
                                    </button>
                                }
                            }).collect_view()}
                        </section>
                    }
                }).collect_view().into_any()
            }}
        </div>
    }
}
