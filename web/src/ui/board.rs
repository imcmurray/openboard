//! 🗂️ The board (lanes of cards you drag between) and the list.

use leptos::html;
use leptos::prelude::*;
use serde_json::json;

use super::{State, today};
use crate::board::{Column, Target, apply_move, columns, drop_index, is_noop, matches};
use crate::cues::{DueState, due_state, stale_days};
use crate::model::{Label, Priority, Task};
use crate::team::initials;

fn visible_columns(state: State) -> Vec<Column> {
    let key = state.project().map(|project| project.key).unwrap_or_default();
    let filter = state.filter.get();
    let mine = state.only_mine.get().then(|| state.my_name());
    let tasks: Vec<Task> = state.tasks.with(|tasks| {
        tasks
            .iter()
            .filter(|task| matches(task, &key, &filter))
            .filter(|task| mine.as_ref().is_none_or(|name| &task.data.assignee == name))
            .cloned()
            .collect()
    });
    state.lanes.with(|lanes| columns(lanes, &tasks))
}

/// Points a drag at `target`, or at nothing when dropping there would leave the card where it is
/// (so no gap opens next to the card being dragged).
fn aim(state: State, target: Target) {
    let Some(dragged) = state.dragging.get_untracked() else { return };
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
    let (Some(dragged), Some(target)) = (dragged, target) else { return };
    let lane_tasks: Vec<Task> = state.tasks.with_untracked(|tasks| {
        let mut lane: Vec<Task> = tasks.iter().filter(|task| task.data.lane_id == target.lane_id).cloned().collect();
        lane.sort_by_key(|task| task.data.sort_order);
        lane
    });
    let index = drop_index(&lane_tasks, &dragged, target.before.as_deref());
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
    state.tasks.set(moved);
    motion::glide(first);
    state.change("move_task", json!({ "id": dragged, "lane_id": target.lane_id, "index": index }), |_| {});
}

#[component]
pub fn Board() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <div class="board">
            {move || visible_columns(state).into_iter().map(|column| view! { <Lane column=column /> }).collect_view()}
        </div>
    }
}

#[component]
fn Lane(column: Column) -> impl IntoView {
    let state = expect_context::<State>();
    let lane_id = column.lane.id.clone();
    let (over_lane, aim_lane, cards_lane, add_lane, end_lane) =
        (lane_id.clone(), lane_id.clone(), lane_id.clone(), lane_id.clone(), lane_id.clone());
    let count = column.tasks.len();
    let key = state.project().map(|project| project.key).unwrap_or_default();
    let next_ids: Vec<Option<String>> =
        column.tasks.iter().skip(1).map(|task| Some(task.data.id.clone())).chain([None]).collect();
    view! {
        <section
            class=format!("lane {}", column.lane.status.css_class())
            class:over=move || state.drop_target.with(|target| target.as_ref().is_some_and(|target| target.lane_id == over_lane))
            on:dragover=move |event| {
                event.prevent_default();
                aim(state, Target { lane_id: aim_lane.clone(), before: None });
            }
            on:drop=move |event| {
                event.prevent_default();
                finish_drop(state, (f64::from(event.client_x()), f64::from(event.client_y())));
            }
        >
            <header class="lane-header">
                <span class="status-dot"></span>
                <span class="lane-name">{column.lane.name.clone()}</span>
                <span class="count">{count}</span>
            </header>
            <div
                class="cards"
                on:dragover=move |event| {
                    event.prevent_default();
                    event.stop_propagation();
                    let elsewhere = state.drop_target.with_untracked(|target| {
                        target.as_ref().is_none_or(|target| target.lane_id != cards_lane)
                    });
                    if elsewhere {
                        aim(state, Target { lane_id: cards_lane.clone(), before: None });
                    }
                }
            >
                {column.tasks.into_iter().zip(next_ids).map(|(task, next_id)| {
                    let lane_id = lane_id.clone();
                    view! {
                        <Slot lane_id=lane_id.clone() before=Some(task.data.id.clone()) />
                        <Card task=task project_key=key.clone() lane_id=lane_id next_id=next_id />
                    }
                }).collect_view()}
                <Slot lane_id=end_lane before=None />
            </div>
            <AddTask lane_id=add_lane />
        </section>
    }
}

/// The gap that opens where a dragged card would land, as tall as the card.
#[component]
fn Slot(lane_id: String, before: Option<String>) -> impl IntoView {
    let state = expect_context::<State>();
    let here = Target { lane_id, before };
    let open = move || state.drop_target.with(|target| target.as_ref() == Some(&here));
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

#[component]
fn Card(task: Task, project_key: String, lane_id: String, next_id: Option<String>) -> impl IntoView {
    let state = expect_context::<State>();
    let id = task.data.id.clone();
    let node = NodeRef::<html::Article>::new();
    let (drag_id, aim_id, open_id, selected_id, dragging_id) =
        (id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
    view! {
        <article
            node_ref=node
            class="card"
            data-task-id=id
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
                aim(state, Target { lane_id: lane_id.clone(), before });
            }
            on:click={
                let open_id = open_id.clone();
                move |_| state.selected.set(Some(open_id.clone()))
            }
            on:keydown=move |event| if event.key() == "Enter" { state.selected.set(Some(open_id.clone())) }
        >
            <TaskSummary task=task project_key=project_key />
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

/// The parts a card and a list row share: id, title, priority, type, labels, due date, agent.
#[component]
pub fn TaskSummary(task: Task, project_key: String) -> impl IntoView {
    let state = expect_context::<State>();
    let labels: Vec<Label> = task.data.label_ids.iter().filter_map(|id| state.label(id)).collect();
    let data = task.data.clone();
    let display_id = task.display_id(&project_key);
    let due = data.due_date.map(|due| match due_state(Some(&due), data.status, &today()) {
        DueState::Overdue => view! {
            <span class="chip due overdue" title=format!("Overdue: was due {due}")>{format!("Overdue {due}")}</span>
        }
        .into_any(),
        DueState::Today => view! { <span class="chip due today">"Due today"</span> }.into_any(),
        DueState::Plain | DueState::None => view! { <span class="chip due">{format!("Due {due}")}</span> }.into_any(),
    });
    // Reads the change times in its own closure, so the chip appears when they arrive.
    let stale = move || {
        let now = js_sys::Date::now() as i64;
        state.activity.with(|activity| stale_days(&task, activity, now)).map(|days| {
            view! { <span class="chip stale" title=format!("No change for {days} days")>{format!("stale {days} d")}</span> }
        })
    };
    view! {
        <div class="card-top">
            <span class="task-id">{display_id}</span>
            <span class="card-signals">
                <PriorityBars priority=data.priority />
                {(!data.assignee.is_empty()).then(|| view! { <Avatar name=data.assignee.clone() /> })}
            </span>
        </div>
        <div class="card-title">{data.title.clone()}</div>
        <div class="chips">
            <span class=format!("chip kind-{}", data.kind.word())>{data.kind.title()}</span>
            {labels.into_iter().map(|label| view! {
                <span class=format!("chip label color-{}", label.color)>{label.name}</span>
            }).collect_view()}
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

#[component]
pub fn PriorityBars(priority: Priority) -> impl IntoView {
    let level = match priority {
        Priority::None => 0,
        Priority::Low => 1,
        Priority::Medium => 2,
        Priority::High => 3,
        Priority::Urgent => 4,
    };
    view! {
        <span class=format!("priority priority-{}", priority.word()) title=priority.title() aria-label=priority.title()>
            {(1..=3).map(|bar| view! { <i class:on={level >= bar}></i> }).collect_view()}
        </span>
    }
}

#[component]
fn AddTask(lane_id: String) -> impl IntoView {
    let state = expect_context::<State>();
    let adding = RwSignal::new(false);
    let create = move |title: String| {
        if title.trim().is_empty() {
            adding.set(false);
            return;
        }
        state.change("create_task", json!({ "lane_id": lane_id.clone(), "title": title, "at_top": false }), |_| {});
    };
    view! {
        {move || if adding.get() {
            let create = create.clone();
            view! {
                <input
                    class="add-task"
                    placeholder="Title, then Enter"
                    autofocus
                    on:keydown=move |event| match event.key().as_str() {
                        "Enter" => {
                            create(event_target_value(&event));
                            event_target::<web_sys::HtmlInputElement>(&event).set_value("");
                        }
                        "Escape" => adding.set(false),
                        _ => {}
                    }
                    on:blur=move |_| adding.set(false)
                />
            }.into_any()
        } else {
            view! { <button class="add" on:click=move |_| adding.set(true)>"+ Add item"</button> }.into_any()
        }}
    }
}

#[component]
pub fn List() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <div class="list">
            {move || {
                let key = state.project().map(|project| project.key).unwrap_or_default();
                let columns = visible_columns(state);
                if columns.iter().all(|column| column.tasks.is_empty()) {
                    return view! { <p class="empty">"No work items match."</p> }.into_any();
                }
                columns.into_iter().filter(|column| !column.tasks.is_empty()).map(|column| {
                    let key = key.clone();
                    view! {
                        <section class=format!("list-group {}", column.lane.status.css_class())>
                            <h2><span class="status-dot"></span>{column.lane.name.clone()}<span class="count">{column.tasks.len()}</span></h2>
                            {column.tasks.into_iter().map(|task| {
                                let id = task.data.id.clone();
                                let selected_id = id.clone();
                                view! {
                                    <button
                                        class="row"
                                        class:selected=move || state.selected.get().as_deref() == Some(selected_id.as_str())
                                        on:click=move |_| state.selected.set(Some(id.clone()))
                                    >
                                        <TaskSummary task=task project_key=key.clone() />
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
