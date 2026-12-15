//! 🏠 Home: what is overdue, due this week and in progress across every open project, and how far
//! each project is.

use leptos::prelude::*;

use super::planning::{ProgressBar, TaskLine};
use super::sidebar::ProjectIconView;
use super::{State, Tab, today};
use crate::home::{due_this_week, in_progress, overdue, project_progress};
use crate::model::{Project, Task};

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
            <List title="Overdue" empty="Nothing overdue." rows=|tasks| overdue(tasks, &today()) due=true />
            <List title="Due this week" empty="Nothing due this week." rows=|tasks| due_this_week(tasks, &today()) due=true />
            <List title="In progress" empty="Nothing in progress." rows=in_progress wide=true />
            <Projects />
        </div>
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
