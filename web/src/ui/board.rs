//! 🗂️ The board (lanes of cards you drag between) and the list.

use leptos::prelude::*;
use serde_json::json;

use super::State;
use crate::board::{Column, columns, drop_index, matches};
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

/// Moves the dragged card into `lane_id`, before `before` or at the end.
fn drop_on(state: State, lane_id: String, before: Option<String>) {
    let Some(dragged) = state.dragging.get_untracked() else { return };
    state.dragging.set(None);
    let lane_tasks: Vec<Task> = state.tasks.with_untracked(|tasks| {
        let mut lane: Vec<Task> = tasks.iter().filter(|task| task.data.lane_id == lane_id).cloned().collect();
        lane.sort_by_key(|task| task.data.sort_order);
        lane
    });
    let index = drop_index(&lane_tasks, &dragged, before.as_deref());
    state.change("move_task", json!({ "id": dragged, "lane_id": lane_id, "index": index }), |_| {});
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
    let drop_lane = lane_id.clone();
    let add_lane = lane_id.clone();
    let count = column.tasks.len();
    let over = RwSignal::new(false);
    let key = state.project().map(|project| project.key).unwrap_or_default();
    view! {
        <section
            class=format!("lane {}", column.lane.status.css_class())
            class:over=move || over.get()
            on:dragover=move |event| {
                event.prevent_default();
                over.set(true);
            }
            on:dragleave=move |_| over.set(false)
            on:drop=move |event| {
                event.prevent_default();
                over.set(false);
                drop_on(state, drop_lane.clone(), None);
            }
        >
            <header class="lane-header">
                <span class="status-dot"></span>
                <span class="lane-name">{column.lane.name.clone()}</span>
                <span class="count">{count}</span>
            </header>
            <div class="cards">
                {column.tasks.into_iter().map(|task| {
                    let lane_id = lane_id.clone();
                    view! { <Card task=task project_key=key.clone() lane_id=lane_id /> }
                }).collect_view()}
            </div>
            <AddTask lane_id=add_lane />
        </section>
    }
}

#[component]
fn Card(task: Task, project_key: String, lane_id: String) -> impl IntoView {
    let state = expect_context::<State>();
    let id = task.data.id.clone();
    let (drag_id, drop_id, open_id, selected_id, dragging_id) = (id.clone(), id.clone(), id.clone(), id.clone(), id);
    view! {
        <article
            class="card"
            draggable="true"
            tabindex="0"
            class:selected=move || state.selected.get().as_deref() == Some(selected_id.as_str())
            class:dragging=move || state.dragging.get().as_deref() == Some(dragging_id.as_str())
            on:dragstart=move |event| {
                if let Some(transfer) = event.data_transfer() {
                    let _ = transfer.set_data("text/plain", &drag_id);
                    transfer.set_effect_allowed("move");
                }
                state.dragging.set(Some(drag_id.clone()));
            }
            on:dragend=move |_| state.dragging.set(None)
            on:drop=move |event| {
                event.prevent_default();
                event.stop_propagation();
                drop_on(state, lane_id.clone(), Some(drop_id.clone()));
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

/// The parts a card and a list row share: id, title, priority, type, labels, due date, agent.
#[component]
pub fn TaskSummary(task: Task, project_key: String) -> impl IntoView {
    let state = expect_context::<State>();
    let labels: Vec<Label> = task.data.label_ids.iter().filter_map(|id| state.label(id)).collect();
    let data = task.data.clone();
    view! {
        <div class="card-top">
            <span class="task-id">{task.display_id(&project_key)}</span>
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
            {data.due_date.map(|due| view! { <span class="chip due">{format!("Due {due}")}</span> })}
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
