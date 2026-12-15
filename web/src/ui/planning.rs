//! 🗺️ A project's Overview, Modules, Labels, and Archived pages.

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::json;

use super::board::{ModuleGlyph, StatusIcon};
use super::{Dialog, State, Tab, today};
use crate::api;
use crate::cues;
use crate::model::{Label, Module, Task};
use crate::planning::{
    Progress, done_of, due_soon, item_count, label_progress, module_progress, newest_archived_first,
    recently_completed, stats, status_counts,
};
use crate::spaces::Scope;

#[component]
pub fn Overview() -> impl IntoView {
    let state = expect_context::<State>();
    let numbers = Memo::new(move |_| state.tasks.with(|tasks| stats(tasks, &today())));
    let progress = Memo::new(move |_| state.tasks.with(|tasks| Progress::of(tasks.iter())));
    let counts = Memo::new(move |_| state.tasks.with(|tasks| status_counts(tasks)));
    let soon = Memo::new(move |_| state.tasks.with(|tasks| due_soon(tasks, &today())));
    let completed = Memo::new(move |_| state.tasks.with(|tasks| recently_completed(tasks)));
    let percent = Signal::derive(move || progress.get().percent());
    let tile = |label: &'static str, value: Signal<usize>| {
        view! {
            <div class="stat-tile">
                <span class="stat-label">{label}</span>
                <span class="stat-value" class:alert={move || label == "Overdue" && value.get() > 0}>{move || value.get()}</span>
            </div>
        }
    };
    view! {
        <div class="plan-page">
            <div class="stat-tiles">
                {tile("Open", Signal::derive(move || numbers.get().open))}
                {tile("In progress", Signal::derive(move || numbers.get().in_progress))}
                {tile("Overdue", Signal::derive(move || numbers.get().overdue))}
                {tile("Done", Signal::derive(move || numbers.get().done))}
            </div>
            <section class="plan-card">
                <h2>"Progress"</h2>
                <ProgressBar percent=percent label="Progress" />
                <ul class="legend">
                    {move || counts.get().into_iter().map(|(status, count)| view! {
                        <li class=status.css_class()>
                            <StatusIcon status=status />
                            {format!("{} {count}", status.title())}
                        </li>
                    }).collect_view()}
                </ul>
                <p class="muted plan-note">{move || format!("{}% done", percent.get())}</p>
            </section>
            <div class="plan-grid">
                <section class="plan-card">
                    <h2>"Due soon"</h2>
                    {move || {
                        let tasks = soon.get();
                        if tasks.is_empty() {
                            return view! { <p class="muted plan-note">"Nothing due in the next 14 days."</p> }.into_any();
                        }
                        tasks.into_iter().map(|task| view! { <TaskLine task=task due=true /> }).collect_view().into_any()
                    }}
                </section>
                <section class="plan-card">
                    <h2>"Recently completed"</h2>
                    {move || {
                        let tasks = completed.get();
                        if tasks.is_empty() {
                            return view! { <p class="muted plan-note">"Nothing finished yet."</p> }.into_any();
                        }
                        tasks.into_iter().map(|task| view! { <TaskLine task=task /> }).collect_view().into_any()
                    }}
                </section>
                <section class="plan-card">
                    <h2>"Modules"</h2>
                    {move || state.modules.with(Vec::is_empty).then(|| view! {
                        <p class="muted plan-note">"No modules yet."</p>
                    })}
                    <For
                        each=move || state.modules.get()
                        key=|module| (module.id.clone(), module.name.clone())
                        children=move |module: Module| {
                            let id = module.id.clone();
                            let progress = Memo::new(move |_| state.tasks.with(|tasks| module_progress(tasks, &id)));
                            view! { <ProgressLine name=module.name scope=Scope::Module(module.id) progress=progress /> }
                        }
                    />
                </section>
                <section class="plan-card">
                    <h2>"Labels"</h2>
                    {move || state.labels.with(Vec::is_empty).then(|| view! {
                        <p class="muted plan-note">"No labels yet."</p>
                    })}
                    <For
                        each=move || state.labels.get()
                        key=|label| (label.id.clone(), label.name.clone(), label.color.clone())
                        children=move |label: Label| {
                            let id = label.id.clone();
                            let progress = Memo::new(move |_| state.tasks.with(|tasks| label_progress(tasks, &id)));
                            view! {
                                <ProgressLine
                                    name=label.name
                                    scope=Scope::Label(label.id)
                                    progress=progress
                                    dot=label.color
                                />
                            }
                        }
                    />
                </section>
                <PeopleCard />
            </div>
        </div>
    }
}

/// Who leads and works on the project, each with their open items in it. Admins change it in
/// Project Settings or on the Organization page.
#[component]
fn PeopleCard() -> impl IntoView {
    let state = expect_context::<State>();
    let rows = Memo::new(move |_| {
        let Some(project_id) = state.project_id.get() else { return Vec::new() };
        let people = state.people.with(|people| {
            state.team.with(|team| {
                crate::org::on_project(people, &project_id, team)
                    .into_iter()
                    .map(|person| (person.name.clone(), person.role == crate::model::ProjectRole::Lead))
                    .collect::<Vec<_>>()
            })
        });
        state.tasks.with(|tasks| {
            people
                .into_iter()
                .map(|(name, lead)| {
                    let open = tasks
                        .iter()
                        .filter(|task| task.data.assignee == name && task.data.status != crate::model::Status::Done)
                        .count();
                    (name, lead, open)
                })
                .collect::<Vec<_>>()
        })
    });
    view! {
        <section class="plan-card people-card">
            <h2>"People"</h2>
            {move || rows.with(Vec::is_empty).then(|| view! {
                <p class="muted plan-note">{move || if state.is_admin() {
                    "Nobody yet. Set a lead and members in Project Settings or on the Organization page."
                } else {
                    "Nobody yet."
                }}</p>
            })}
            <ul class="people-list">
                {move || rows.get().into_iter().map(|(name, lead, open)| view! {
                    <li>
                        <span class="avatar" aria-hidden="true">{crate::team::initials(&name)}</span>
                        <span class="people-name">{name}</span>
                        {lead.then(|| view! { <span class="chip people-lead">"Lead"</span> })}
                        <span class="muted people-open">{format!("{open} open")}</span>
                    </li>
                }).collect_view()}
            </ul>
            <Show when=move || state.is_admin()>
                <button
                    type="button"
                    class="button"
                    on:click=move |_| {
                        if let Some(id) = state.project_id.get_untracked() {
                            super::board_menus::open_settings(state, id);
                        }
                    }
                >"Edit People…"</button>
            </Show>
        </section>
    }
}

/// A task that opens in the panel; with `due`, its due date too.
#[component]
pub(super) fn TaskLine(task: Task, #[prop(optional)] due: bool) -> impl IntoView {
    let state = expect_context::<State>();
    let shown = task.display_id(&state.project_key(&task.data.project_id));
    let title = task.data.title.clone();
    let date = task.data.due_date.clone().filter(|_| due);
    let overdue = cues::is_overdue(&task, &today());
    view! {
        <button type="button" class="plan-row" on:click=move |_| state.select_task(&task)>
            <span class="task-id">{shown}</span>
            <span class="plan-title" title=title.clone()>{title.clone()}</span>
            {date.map(|date| view! { <span class="plan-due" class:overdue=overdue>{date}</span> })}
        </button>
    }
}

/// A module's or label's progress on Overview, opening the board narrowed to it.
#[component]
fn ProgressLine(
    name: String,
    scope: Scope,
    progress: Memo<Progress>,
    #[prop(optional, into)] dot: Option<String>,
) -> impl IntoView {
    let state = expect_context::<State>();
    let label = format!("{name} progress");
    view! {
        <button type="button" class="plan-row progress-line" on:click=move |_| state.set_scope(Some(scope.clone()))>
            {dot.map(|color| view! { <span class=format!("dot color-{color}") aria-hidden="true"></span> })}
            <span class="plan-title" title=name.clone()>{name.clone()}</span>
            <span class="plan-count">{move || format!("{}/{}", progress.get().done, progress.get().total)}</span>
            <ProgressBar percent=Signal::derive(move || progress.get().percent()) label=label />
        </button>
    }
}

/// The bar, numbers, and "View on Board" of a module or label card.
fn card_progress(name: &str, progress: Memo<Progress>) -> impl IntoView + use<> {
    let percent = Signal::derive(move || progress.get().percent());
    view! {
        <ProgressBar percent=percent label=format!("{name} progress") />
        <p class="plan-figures">
            <span>{move || done_of(progress.get())}</span>
            <span>{move || format!("{}%", percent.get())}</span>
        </p>
    }
}

fn view_on_board(state: State, scope: Scope) -> impl IntoView {
    view! {
        <button type="button" class="button" on:click=move |_| state.set_scope(Some(scope.clone()))>
            "View on Board"
        </button>
    }
}

#[component]
pub fn ModulesPage() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <div class="plan-page">
            {move || state.modules.with(Vec::is_empty).then(|| view! {
                <div class="empty">
                    <h2>"No Modules Yet"</h2>
                    <p>"A module groups related work, like an epic or a feature, so you can see how far it is."</p>
                </div>
            })}
            <div class="plan-grid">
                <For
                    each=move || state.modules.get()
                    key=|module| (module.id.clone(), module.name.clone(), module.description.clone())
                    children=move |module: Module| view! { <ModuleCard module=module /> }
                />
            </div>
        </div>
    }
}

#[component]
fn ModuleCard(module: Module) -> impl IntoView {
    let state = expect_context::<State>();
    let id = module.id.clone();
    let progress = Memo::new(move |_| state.tasks.with(|tasks| module_progress(tasks, &id)));
    let none = module.description.is_empty();
    let description = if none { "No description.".to_string() } else { module.description };
    let (edit_id, delete_id) = (module.id.clone(), module.id.clone());
    view! {
        <article class="plan-card">
            <header class="plan-head">
                <ModuleGlyph />
                <h2 title=module.name.clone()>{module.name.clone()}</h2>
            </header>
            <p class="plan-description" class:muted=none>{description}</p>
            {card_progress(&module.name, progress)}
            <div class="plan-actions">
                {view_on_board(state, Scope::Module(module.id))}
                {move || state.is_admin().then(|| {
                    let (edit_id, delete_id) = (edit_id.clone(), delete_id.clone());
                    view! {
                        <button
                            type="button"
                            class="button"
                            on:click=move |_| state.dialog.set(Some(Dialog::ModuleEditor(Some(edit_id.clone()))))
                        >"Edit…"</button>
                        <button
                            type="button"
                            class="button"
                            on:click=move |_| state.dialog.set(Some(Dialog::DeleteModule(delete_id.clone())))
                        >"Delete"</button>
                    }
                })}
            </div>
        </article>
    }
}

#[component]
pub fn LabelsPage() -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <div class="plan-page">
            {move || state.labels.with(Vec::is_empty).then(|| view! {
                <div class="empty">
                    <h2>"No Labels Yet"</h2>
                    <p>"Labels sort work across modules, like Bug, Design, or Docs."</p>
                </div>
            })}
            <div class="plan-grid">
                <For
                    each=move || state.labels.get()
                    key=|label| (label.id.clone(), label.name.clone(), label.color.clone())
                    children=move |label: Label| view! { <LabelCard label=label /> }
                />
            </div>
        </div>
    }
}

#[component]
fn LabelCard(label: Label) -> impl IntoView {
    let state = expect_context::<State>();
    let id = label.id.clone();
    let progress = Memo::new(move |_| state.tasks.with(|tasks| label_progress(tasks, &id)));
    view! {
        <article class="plan-card">
            <header class="plan-head">
                <span class=format!("dot color-{}", label.color) aria-hidden="true"></span>
                <h2 title=label.name.clone()>{label.name.clone()}</h2>
            </header>
            <p class="muted plan-note plan-count">{move || item_count(progress.get().total)}</p>
            {card_progress(&label.name, progress)}
            <div class="plan-actions">{view_on_board(state, Scope::Label(label.id))}</div>
        </article>
    }
}

#[component]
pub fn ArchivedPage() -> impl IntoView {
    let state = expect_context::<State>();
    // None until the first answer.
    let rows = RwSignal::new(None::<Vec<Task>>);
    Effect::new(move |_| {
        state.revision.track();
        let Some(project_id) = state.project_id.get() else { return };
        if state.tab.get_untracked() != Tab::Archived {
            return;
        }
        spawn_local(async move {
            match api::call::<Vec<Task>>("archived_tasks", json!({ "project_id": project_id })).await {
                Ok(tasks) => {
                    if state.project_id.get_untracked().as_deref() != Some(project_id.as_str()) {
                        return;
                    }
                    let loaded = Some(newest_archived_first(tasks));
                    // The page may be gone by now.
                    if rows.try_with_untracked(|current| current != &loaded) == Some(true) {
                        rows.set(loaded);
                    }
                }
                Err(error) => state.report(error),
            }
        });
    });
    view! {
        <div class="plan-page">
            {move || match rows.get() {
                None => view! { <p class="muted plan-note">"Loading…"</p> }.into_any(),
                Some(tasks) if tasks.is_empty() => view! {
                    <div class="empty">
                        <h2>"Nothing Archived"</h2>
                        <p>"Archive a work item from its menu. It waits here until you restore it."</p>
                    </div>
                }.into_any(),
                Some(tasks) => view! {
                    <ul class="archived-list">
                        {tasks.into_iter().map(|task| view! { <ArchivedRow task=task rows=rows /> }).collect_view()}
                    </ul>
                    <p class="muted plan-note">"Agents archive instead of deleting, so nothing is lost by accident."</p>
                }.into_any(),
            }}
        </div>
    }
}

#[component]
fn ArchivedRow(task: Task, rows: RwSignal<Option<Vec<Task>>>) -> impl IntoView {
    let state = expect_context::<State>();
    let shown = task.display_id(&state.project_key(&task.data.project_id));
    let now = js_sys::Date::now() as i64;
    let when = task.data.archived_at.map(|at| super::relative_time(now, at));
    let (id, title) = (task.data.id, task.data.title);
    let (restore_id, delete_id, delete_title) = (id.clone(), id, title.clone());
    view! {
        <li class="archived-row">
            <span class="task-id">{shown}</span>
            <span class="archived-title">{title}</span>
            {when.map(|when| view! { <span class="muted archived-when">{when}</span> })}
            <span class="plan-actions">
                <button
                    type="button"
                    class="button"
                    on:click=move |_| {
                        let id = restore_id.clone();
                        state.change("restore_task", json!({ "id": id }), |_| {});
                        // Last, since it takes this row away.
                        rows.update(|rows| {
                            if let Some(rows) = rows {
                                rows.retain(|task| task.data.id != id);
                            }
                        });
                    }
                >"Restore"</button>
                {move || state.is_admin().then(|| {
                    let (id, title) = (delete_id.clone(), delete_title.clone());
                    view! {
                        <button
                            type="button"
                            class="button"
                            on:click=move |_| {
                                let dialog = Dialog::DeleteArchived { id: id.clone(), title: title.clone() };
                                state.dialog.set(Some(dialog));
                            }
                        >"Delete…"</button>
                    }
                })}
            </span>
        </li>
    }
}

/// How far along something is, in `color` or else the current project's color.
#[component]
pub(super) fn ProgressBar(
    #[prop(into)] percent: Signal<u32>,
    #[prop(into)] label: String,
    #[prop(optional_no_strip)] color: Option<String>,
) -> impl IntoView {
    let state = expect_context::<State>();
    let class = move || match color.clone().or_else(|| state.project().map(|project| project.color)) {
        Some(color) => format!("progress-bar color-{color}"),
        None => "progress-bar".to_string(),
    };
    view! {
        <span
            class=class
            role="progressbar"
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow=move || percent.get().to_string()
            aria-label=label
        >
            <span class="progress-fill" style:width=move || format!("{}%", percent.get())></span>
        </span>
    }
}
