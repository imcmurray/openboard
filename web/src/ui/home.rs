//! 🏠 Home: what is overdue, due this week and in progress across every open project, and how far
//! each project is.

use leptos::prelude::*;
use serde_json::json;

use super::planning::{ProgressBar, TaskLine};
use super::sidebar::ProjectIconView;
use super::{State, Tab, today};
use crate::home::{due_this_week, in_progress, overdue, project_progress};
use crate::model::{Project, Task};
use crate::reminders::{self, Reminder};

#[component]
pub fn Home() -> impl IntoView {
    let state = expect_context::<State>();
    let empty = Memo::new(move |_| state.projects.with(Vec::is_empty));
    move || {
        if empty.get() { view! { <Empty /> }.into_any() } else { view! { <Cards /> }.into_any() }
    }
}

#[component]
fn Empty() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <div class="empty">
            <h2>"No projects yet"</h2>
            {move || if state.is_admin() {
                view! {
                    <p>"Create a project to start planning."</p>
                    <button
                        type="button"
                        class="button primary"
                        on:click=move |_| {
                            state.set_sidebar_hidden(false);
                            state.adding_project.set(true);
                        }
                    >"New Project"</button>
                }.into_any()
            } else {
                view! { <p>"Ask an admin to create a project for the team."</p> }.into_any()
            }}
        </div>
    }
}

#[component]
fn Cards() -> impl IntoView {
    view! {
        <div class="home">
            <Reminders />
            <ComingUp />
            <List title="Overdue" empty="Nothing overdue." rows=|tasks| overdue(tasks, &today()) due=true />
            <List title="Due this week" empty="Nothing due this week." rows=|tasks| due_this_week(tasks, &today()) due=true />
            <List title="In progress" empty="Nothing in progress." rows=in_progress wide=true />
            <Projects />
        </div>
    }
}

/// The reminders that came and nobody has dismissed or snoozed yet. Everyone sees them, Basics too.
#[component]
fn Reminders() -> impl IntoView {
    let state = expect_context::<State>();
    let came = Memo::new(move |_| state.reminders.with(|reminders| reminders::fired(reminders)));
    view! {
        <Show when=move || came.with(|came| !came.is_empty())>
            <section class="plan-card wide home-reminders">
                <h2>"Reminders"</h2>
                <For
                    each=move || came.get()
                    key=|reminder| {
                        (
                            reminder.id.clone(),
                            reminder.task_id.clone(),
                            reminder.last_fired_at,
                            reminder.note.clone(),
                            reminder.last_error.clone(),
                            reminder.notes.len(),
                        )
                    }
                    children=move |reminder: Reminder| view! { <ReminderRow reminder=reminder /> }
                />
            </section>
        </Show>
    }
}

/// One reminder that came: what it was for, who for, and Dismiss or Snooze.
#[component]
fn ReminderRow(reminder: Reminder) -> impl IntoView {
    let state = expect_context::<State>();
    let menu = RwSignal::new(false);
    let snooze_button = NodeRef::<leptos::html::Button>::new();
    let mine = reminder.person == state.my_name();
    // An item that was deleted leaves only the reminder, which is named by its own id.
    let target = reminder.task_id.clone().unwrap_or_else(|| reminder.id.clone());
    let dismiss_target = target.clone();
    let name = format!("{} {}", reminder.task_key, reminder.title);
    let title = match reminder.task_id {
        Some(_) => {
            let key = reminder.task_key.clone();
            view! {
                <button type="button" class="reminder-item" on:click=move |_| state.open_reference(key.clone())>{name}</button>
            }
            .into_any()
        }
        None => view! { <span class="reminder-item">{name}</span> }.into_any(),
    };
    let came = reminder.last_fired_at.map(|at| crate::time::local_date(at, super::timezone_offset(at)));
    let snooze = move |until: Option<String>| {
        menu.set(false);
        if let Some(until) = until {
            state.change("snooze_reminder", json!({ "task_id": target, "until": until }), |_| {});
        }
    };
    let snooze_week = snooze.clone();
    let snooze_month = snooze;
    view! {
        <div class="reminder-row" class:mine=mine>
            <div class="reminder-main">
                {title}
                {(!reminder.note.is_empty()).then(|| view! { <span class="reminder-note">{reminder.note.clone()}</span> })}
                {reminders::notes_count_text(reminder.notes.len())
                    .map(|text| view! { <span class="reminder-notes-count muted">{text}</span> })}
            </div>
            <div class="reminder-meta muted">
                <span>{format!("For {}", reminder.person)}</span>
                {came.map(|date| view! { <span>{format!("Came {date}")}</span> })}
            </div>
            {reminder.last_error.clone().map(|error| view! { <p class="reminder-error">{error}</p> })}
            <div class="reminder-buttons">
                <button type="button" class="button subtle" on:click=move |_| {
                    state.change("dismiss_reminder", json!({ "task_id": dismiss_target }), |_| {});
                }>"Dismiss"</button>
                <span
                    class="snooze"
                    on:keydown=move |event| {
                        if event.key() == "Escape" && menu.get_untracked() {
                            event.stop_propagation();
                            menu.set(false);
                            if let Some(button) = snooze_button.get() {
                                let _ = button.focus();
                            }
                        }
                    }
                >
                    <button
                        type="button"
                        class="button subtle"
                        node_ref=snooze_button
                        aria-haspopup="true"
                        aria-expanded=move || menu.get().to_string()
                        on:click=move |_| menu.update(|open| *open = !*open)
                    >"Snooze"</button>
                    <Show when=move || menu.get()>
                        <div class="snooze-menu" role="group" aria-label="Snooze for">
                            <button type="button" class="button subtle" on:click={
                                let snooze = snooze_week.clone();
                                move |_| snooze(reminders::add_days(&today(), 7))
                            }>"1 week"</button>
                            <button type="button" class="button subtle" on:click={
                                let snooze = snooze_month.clone();
                                move |_| snooze(reminders::add_months(&today(), 1))
                            }>"1 month"</button>
                        </div>
                    </Show>
                </span>
            </div>
        </div>
    }
}

/// Reminders coming in the next month.
#[component]
fn ComingUp() -> impl IntoView {
    let state = expect_context::<State>();
    let coming = Memo::new(move |_| state.reminders.with(|reminders| reminders::coming_up(reminders, &today())));
    view! {
        <Show when=move || coming.with(|coming| !coming.is_empty())>
            <section class="plan-card wide home-coming-up">
                <h3>"Coming up"</h3>
                <ul class="coming-list">
                    {move || coming.get().into_iter().map(|reminder| view! {
                        <li class="coming-row">
                            <span class="reminder-date">{reminder.remind_on}</span>
                            <span class="reminder-item">{format!("{} {}", reminder.task_key, reminder.title)}</span>
                            <span class="muted">{format!("For {}", reminder.person)}</span>
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        </Show>
    }
}

/// One card of work items from every project.
#[component]
fn List(
    title: &'static str,
    empty: &'static str,
    rows: fn(&[Task]) -> Vec<Task>,
    #[prop(optional)] due: bool,
    #[prop(optional)] wide: bool,
) -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <section class="plan-card" class:wide=wide>
            <h2>{title}</h2>
            {move || {
                // A row shows its project's key.
                state.projects.track();
                let tasks = state.all_tasks.with(|tasks| rows(tasks));
                if tasks.is_empty() {
                    return view! { <p class="muted plan-note">{empty}</p> }.into_any();
                }
                tasks.into_iter().map(|task| view! { <TaskLine task=task due=due /> }).collect_view().into_any()
            }}
        </section>
    }
}

#[component]
fn Projects() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <section class="plan-card wide">
            <h2>"Projects"</h2>
            <div class="project-tiles">
                // The projects you lead come first, then the ones you're on, then the rest.
                <For
                    each=move || {
                        let projects = state.projects.get();
                        let ids: Vec<String> = projects.iter().map(|project| project.id.clone()).collect();
                        let order = state.people.with(|people| crate::org::mine_first(&ids, people, &state.my_name()));
                        order.into_iter().filter_map(|id| projects.iter().find(|project| project.id == id).cloned()).collect::<Vec<_>>()
                    }
                    key=|project| {
                        (project.id.clone(), project.name.clone(), project.key.clone(), project.color.clone(), project.icon.clone())
                    }
                    children=move |project: Project| view! { <Tile project=project /> }
                />
            </div>
        </section>
    }
}

#[component]
fn Tile(project: Project) -> impl IntoView {
    let state = expect_context::<State>();
    let id = project.id.clone();
    let progress = {
        let id = id.clone();
        Memo::new(move |_| state.all_tasks.with(|tasks| project_progress(tasks, &id)))
    };
    let label = format!("{} progress", project.name);
    let lead_id = id.clone();
    view! {
        <button type="button" class="project-tile" on:click=move |_| state.open_project_at(id.clone(), Tab::Board)>
            <span class="tile-head">
                <ProjectIconView icon=project.icon color=project.color.clone() />
                <span class="tile-name" title=project.name.clone()>{project.name.clone()}</span>
                <span class="project-key">{project.key}</span>
            </span>
            {move || state.lead_of(&lead_id).map(|lead| view! {
                <span class="tile-lead muted">
                    <span class="avatar" aria-hidden="true">{crate::team::initials(&lead)}</span>
                    {format!("Lead: {lead}")}
                </span>
            })}
            <ProgressBar percent=Signal::derive(move || progress.get().percent()) label=label color=Some(project.color) />
            <span class="tile-figures">
                <span>{move || format!("{} open", progress.get().total - progress.get().done)}</span>
                <span>{move || format!("{}% done", progress.get().percent())}</span>
            </span>
        </button>
    }
}
