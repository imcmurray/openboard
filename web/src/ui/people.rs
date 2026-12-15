//! 👥 My work (what's assigned to you, across projects) and Team (who is doing what).

use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen::JsCast;

use super::board::{Avatar, StatusIcon, TaskSummary, fresh_style, new_highlight};
use super::{State, today};
use crate::model::{Status, Task};
use crate::team::{self, Person, RECENT_DAYS};

/// A task as a row that opens it in the panel, with its project's key. On the Team page
/// (`draggable`) it can be dropped on a person's card to assign it to them. A `div` and not a
/// `button`, since Firefox starts no drag on a button.
#[component]
fn TaskRow(task: Task, #[prop(optional)] draggable: bool) -> impl IntoView {
    let state = expect_context::<State>();
    let key = state.project_key(&task.data.project_id);
    let (selected_id, dragging_id, drag_id) = (task.data.id.clone(), task.data.id.clone(), task.data.id.clone());
    let (opened, keyed) = (task.clone(), task.clone());
    let (fresh_id, title_id) = (task.data.id.clone(), task.data.id.clone());
    let fresh = Memo::new(move |_| fresh_style(state, &fresh_id));
    // A new item says so first; the drag hint follows on the Team page.
    let title = move || {
        let new = new_highlight(state, &title_id).map(|(_, title)| title);
        let drag = draggable.then_some("Drag onto a person to assign it to them".to_string());
        match (new, drag) {
            (Some(new), Some(drag)) => Some(format!("{new}. {drag}")),
            (new, drag) => new.or(drag),
        }
    };
    view! {
        <div
            class="row"
            role="button"
            tabindex="0"
            draggable=draggable.then_some("true")
            title=title
            class:fresh=move || fresh.with(Option::is_some)
            style=move || fresh.get()
            class:selected=move || state.selected.get().as_deref() == Some(selected_id.as_str())
            class:dragging=move || state.dragging.get().as_deref() == Some(dragging_id.as_str())
            on:click=move |_| state.select_task(&opened)
            on:keydown=move |event| if matches!(event.key().as_str(), "Enter" | " ") {
                event.prevent_default();
                state.select_task(&keyed);
            }
            on:dragstart=move |event| {
                if let Some(transfer) = event.data_transfer() {
                    let _ = transfer.set_data("text/plain", &drag_id);
                    transfer.set_effect_allowed("move");
                }
                state.drop_person.set(None);
                state.dragging.set(Some(drag_id.clone()));
            }
            on:dragend=move |_| {
                state.dragging.set(None);
                state.drop_person.set(None);
            }
        >
            <TaskSummary task=task project_key=key />
        </div>
    }
}

/// The new assignee if the row being dragged were dropped on `target`'s card, or `None` when that
/// changes nothing.
fn reassignment(state: State, target: &str) -> Option<(String, String)> {
    let id = state.dragging.get_untracked()?;
    let task = state.all_tasks.with_untracked(|tasks| tasks.iter().find(|task| task.data.id == id).cloned())?;
    let assignee = state.team.with_untracked(|members| team::reassign(&task, target, members))?;
    Some((id, assignee))
}

/// Assigns the dropped row at once on the page, then tells the server (a refusal puts it back).
fn drop_on(state: State, target: &str) {
    let change = reassignment(state, target);
    state.dragging.set(None);
    state.drop_person.set(None);
    let Some((id, assignee)) = change else { return };
    state.all_tasks.update(|tasks| {
        if let Some(task) = tasks.iter_mut().find(|task| task.data.id == id) {
            task.data.assignee = assignee.clone();
        }
    });
    state.change("set_task_assignee", json!({ "id": id, "assignee": assignee }), |_| {});
}

/// A person's card (or Unassigned, with an empty `target`) as a place to drop rows on.
#[component]
fn DropZone(target: String, class: &'static str, #[prop(optional)] me: bool, children: Children) -> impl IntoView {
    let state = expect_context::<State>();
    let (over, hovered, dropped, left) = (target.clone(), target.clone(), target.clone(), target);
    view! {
        <article
            class=class
            class:me=me
            class:drop-target=move || state.drop_person.get().as_deref() == Some(hovered.as_str())
            on:dragover=move |event| {
                if reassignment(state, &over).is_none() { return; }
                event.prevent_default();
                if let Some(transfer) = event.data_transfer() {
                    transfer.set_drop_effect("move");
                }
                if state.drop_person.get_untracked().as_deref() != Some(over.as_str()) {
                    state.drop_person.set(Some(over.clone()));
                }
            }
            on:dragleave=move |event| {
                // Leaving for one of the card's own rows is still over the card.
                let card = event.current_target().and_then(|target| target.dyn_into::<web_sys::Node>().ok());
                let into = event.related_target().and_then(|target| target.dyn_into::<web_sys::Node>().ok());
                let inside = card.zip(into).is_some_and(|(card, into)| card.contains(Some(&into)));
                if !inside && state.drop_person.get_untracked().as_deref() == Some(left.as_str()) {
                    state.drop_person.set(None);
                }
            }
            on:drop=move |event| {
                event.prevent_default();
                drop_on(state, &dropped);
            }
        >
            {children()}
        </article>
    }
}

#[component]
pub fn MyWork() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <div class="list">
            {move || {
                let mine = state.all_tasks.with(|tasks| team::my_work(tasks, &state.my_name()));
                if mine.is_empty() {
                    return view! {
                        <div class="empty">
                            <h2>"Nothing is assigned to you"</h2>
                            <p>"Open an item on a board and choose “Assign to me”, or ask a teammate to assign you one."</p>
                        </div>
                    }.into_any();
                }
                [(Status::Doing, "In progress"), (Status::Todo, "To do"), (Status::Backlog, "Backlog")]
                    .into_iter()
                    .filter_map(|(status, title)| {
                        let tasks: Vec<Task> = mine.iter().filter(|task| task.data.status == status).cloned().collect();
                        (!tasks.is_empty()).then(|| view! {
                            <section class=format!("list-group {}", status.css_class())>
                                <h2><StatusIcon status=status />{title}<span class="count">{tasks.len()}</span></h2>
                                {tasks.into_iter().map(|task| view! { <TaskRow task=task /> }).collect_view()}
                            </section>
                        })
                    })
                    .collect_view()
                    .into_any()
            }}
        </div>
    }
}

/// How many rows each part of a person's card shows before "and N more".
const SHOWN: usize = 5;

#[component]
fn Section(title: &'static str, status: Status, tasks: Vec<Task>, empty: &'static str) -> impl IntoView {
    let hidden = tasks.len().saturating_sub(SHOWN);
    view! {
        <section class=format!("person-section {}", status.css_class())>
            <h3><StatusIcon status=status />{title}<span class="count">{tasks.len()}</span></h3>
            {if tasks.is_empty() {
                view! { <p class="muted">{empty}</p> }.into_any()
            } else {
                view! {
                    {tasks.into_iter().take(SHOWN).map(|task| view! { <TaskRow task=task draggable=true /> }).collect_view()}
                    {(hidden > 0).then(|| view! { <p class="muted">{format!("and {hidden} more")}</p> })}
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn PersonCard(person: Person) -> impl IntoView {
    let state = expect_context::<State>();
    let is_me = person.name == state.my_name();
    let status = match (person.doing.len(), person.next.len()) {
        (0, 0) => "Nothing on their plate".to_string(),
        (0, next) => format!("{next} to do, nothing in progress"),
        (doing, next) => format!("{doing} in progress · {next} to do"),
    };
    let (overdue, stale) = (person.overdue, person.stale);
    let lead_name = person.name.clone();
    view! {
        <DropZone target=person.name.clone() class="person" me=is_me>
            <header>
                <Avatar name=person.name.clone() />
                <div>
                    <h2>{person.name.clone()}{is_me.then_some(" (you)")}{(!person.on_team).then_some(" (not on the team)")}</h2>
                    <p class="muted">{status}</p>
                    {move || {
                        let led: Vec<String> = state.people.with(|people| state.projects.with(|projects| {
                            let ids: Vec<String> = projects.iter().map(|project| project.id.clone()).collect();
                            crate::org::led_by(people, &ids, &lead_name)
                                .into_iter()
                                .map(|id| state.project_key(&id))
                                .collect()
                        }));
                        (!led.is_empty()).then(|| view! { <p class="muted person-leads">{format!("Leads {}", led.join(", "))}</p> })
                    }}
                    {(overdue > 0 || stale > 0).then(|| view! {
                        <p class="count-badges">
                            {(overdue > 0).then(|| view! { <span class="count-badge overdue">{format!("{overdue} overdue")}</span> })}
                            {(stale > 0).then(|| view! { <span class="count-badge stale">{format!("{stale} stale")}</span> })}
                        </p>
                    })}
                </div>
            </header>
            <Section title="In progress" status=Status::Doing tasks=person.doing empty="Nothing in progress." />
            <Section title="Up next" status=Status::Todo tasks=person.next empty="Nothing to do next." />
        </DropZone>
    }
}

/// A finished item: its id, title, and when it was done. Opens it in the panel.
#[component]
fn DoneEntry(task: Task, now: i64) -> impl IntoView {
    let state = expect_context::<State>();
    let display_id = task.display_id(&state.project_key(&task.data.project_id));
    let title = task.data.title.clone();
    let finished = task.data.completed_at.map(|at| super::relative_time(now, at));
    let selected_id = task.data.id.clone();
    view! {
        <button
            class="week-entry"
            class:selected=move || state.selected.get().as_deref() == Some(selected_id.as_str())
            on:click=move |_| state.select_task(&task)
        >
            <span class="task-id">{display_id}</span>
            <span class="week-title">{title}</span>
            <span class="week-when muted">{finished}</span>
        </button>
    }
}

/// What each person finished in the last `RECENT_DAYS` days, newest first.
#[component]
fn DoneThisWeek(people: Vec<(String, Vec<Task>)>, now: i64) -> impl IntoView {
    view! {
        <section class="week">
            <h2>"Done this week"</h2>
            {if people.is_empty() {
                view! { <p class="muted">{format!("Nothing finished in the last {RECENT_DAYS} days.")}</p> }.into_any()
            } else {
                people.into_iter().map(|(name, tasks)| view! {
                    <div class="week-person">
                        <h3>{name}<span class="count">{tasks.len()}</span></h3>
                        {tasks.into_iter().map(|task| view! { <DoneEntry task=task now=now /> }).collect_view()}
                    </div>
                }).collect_view().into_any()
            }}
        </section>
    }
}

#[component]
pub fn TeamPage() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <div class="team">
            {move || {
                let now = js_sys::Date::now() as i64;
                let today = today();
                let summary = state.team.with(|members| {
                    state.all_tasks.with(|tasks| {
                        state.activity.with(|activity| team::summary(members, tasks, now, &today, activity))
                    })
                });
                let unassigned = summary.unassigned;
                let finished: Vec<(String, Vec<Task>)> = summary
                    .people
                    .iter()
                    .filter(|person| !person.done_lately.is_empty())
                    .map(|person| (person.name.clone(), person.done_lately.clone()))
                    .collect();
                view! {
                    {summary.people.into_iter().map(|person| view! { <PersonCard person=person /> }).collect_view()}
                    <DropZone target=String::new() class="person unassigned">
                        <header>
                            <span class="avatar empty-avatar" aria-hidden="true">"?"</span>
                            <div>
                                <h2>"Unassigned"</h2>
                                <p class="muted">"In progress or to do, and nobody has taken it."</p>
                            </div>
                        </header>
                        <Section title="Open" status=Status::Todo tasks=unassigned empty="Everything open has an owner." />
                    </DropZone>
                    <DoneThisWeek people=finished now=now />
                }
            }}
        </div>
        <p class="team-note muted">{format!("“Done” counts items finished in the last {RECENT_DAYS} days, by assignee.")}</p>
    }
}
