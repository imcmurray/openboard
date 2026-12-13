//! 👥 My work (what's assigned to you, across projects) and Team (who is doing what).

use leptos::prelude::*;

use super::board::{Avatar, TaskSummary};
use super::{State, today};
use crate::model::{Status, Task};
use crate::team::{self, Person, RECENT_DAYS};
use crate::time;

/// A task as a row that opens it in the panel, with its project's key.
#[component]
fn TaskRow(task: Task) -> impl IntoView {
    let state = expect_context::<State>();
    let key = state.project_key(&task.data.project_id);
    let selected_id = task.data.id.clone();
    let opened = task.clone();
    view! {
        <button
            class="row"
            class:selected=move || state.selected.get().as_deref() == Some(selected_id.as_str())
            on:click=move |_| state.select_task(&opened)
        >
            <TaskSummary task=task project_key=key />
        </button>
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
                                <h2><span class="status-dot"></span>{title}<span class="count">{tasks.len()}</span></h2>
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
            <h3><span class="status-dot"></span>{title}<span class="count">{tasks.len()}</span></h3>
            {if tasks.is_empty() {
                view! { <p class="muted">{empty}</p> }.into_any()
            } else {
                view! {
                    {tasks.into_iter().take(SHOWN).map(|task| view! { <TaskRow task=task /> }).collect_view()}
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
    view! {
        <article class="person" class:me=is_me>
            <header>
                <Avatar name=person.name.clone() />
                <div>
                    <h2>{person.name.clone()}{is_me.then_some(" (you)")}{(!person.on_team).then_some(" (not on the team)")}</h2>
                    <p class="muted">{status}</p>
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
        </article>
    }
}

/// A finished item: its id, title, and when it was done. Opens it in the panel.
#[component]
fn DoneEntry(task: Task, now: i64) -> impl IntoView {
    let state = expect_context::<State>();
    let display_id = task.display_id(&state.project_key(&task.data.project_id));
    let title = task.data.title.clone();
    let finished = task.data.completed_at.map(|at| time::relative(now, at));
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
                    <article class="person unassigned">
                        <header>
                            <span class="avatar empty-avatar" aria-hidden="true">"?"</span>
                            <div>
                                <h2>"Unassigned"</h2>
                                <p class="muted">"In progress or to do, and nobody has taken it."</p>
                            </div>
                        </header>
                        <Section title="Open" status=Status::Todo tasks=unassigned empty="Everything open has an owner." />
                    </article>
                    <DoneThisWeek people=finished now=now />
                }
            }}
        </div>
        <p class="team-note muted">{format!("“Done” counts items finished in the last {RECENT_DAYS} days, by assignee.")}</p>
    }
}
