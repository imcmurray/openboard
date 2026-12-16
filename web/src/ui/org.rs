//! 🧭 Organization: who leads and works on each project, as one grid of projects by people. Admins
//! click a cell to change it (not on it → member → lead); everyone else sees it read-only. For
//! organizing only: nobody sees more or less for it.

use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};

use super::sidebar::ProjectIconView;
use super::{Dialog, State};
use crate::api;
use crate::level::{self, Level};
use crate::model::{Project, Role};
use crate::org::{Place, place, with_place};
use crate::team::initials;

#[component]
pub fn OrganizationPage() -> impl IntoView {
    let state = expect_context::<State>();
    let note = move || {
        if state.is_admin() {
            "Who leads and works on each project. Click a cell to change it: not on it, member, lead. A project \
             has one lead; new work items there start assigned to them. Everyone still sees every project. \
             View sets how much of OpenBoard each member sees: Basics to start, Everyday for the rest. It hides \
             controls and changes nothing anyone may do; a new view shows the next time they open OpenBoard."
        } else {
            "Who leads and works on each project. Everyone still sees every project."
        }
    };
    view! {
        <div class="org">
            <p class="muted org-note">{note}</p>
            {move || {
                if state.projects.with(Vec::is_empty) {
                    return view! { <p class="muted">"No projects yet."</p> }.into_any();
                }
                let names: Vec<String> = state.team.with(|team| team.iter().map(|teammate| teammate.name.clone()).collect());
                view! {
                    <div class="org-scroll">
                        <table class="org-grid">
                            <thead>
                                <tr>
                                    <th scope="col" class="org-project-head">"Project"</th>
                                    {names.iter().map(|name| {
                                        let renamed = name.clone();
                                        view! {
                                            <th scope="col">
                                                <span class="org-person">
                                                    <span class="avatar" aria-hidden="true">{initials(name)}</span>
                                                    <span>{name.clone()}</span>
                                                    <Show when=move || state.is_admin()>
                                                        <button
                                                            type="button"
                                                            class="org-rename"
                                                            aria-label=format!("Rename {renamed}")
                                                            title=format!("Rename {renamed}…")
                                                            on:click={
                                                                let renamed = renamed.clone();
                                                                move |_| state.dialog.set(Some(Dialog::RenamePerson(renamed.clone())))
                                                            }
                                                        >
                                                            <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 13l1-3.5 7-7 2.5 2.5-7 7zM10 4l2 2" /></svg>
                                                        </button>
                                                    </Show>
                                                </span>
                                            </th>
                                        }
                                    }).collect_view()}
                                </tr>
                                {state.is_admin().then(|| {
                                    let names = names.clone();
                                    view! {
                                        <tr class="org-levels">
                                            <th scope="row" class="org-project-head">"View"</th>
                                            {names.into_iter().map(|name| view! { <td><LevelChoice name=name /></td> }).collect_view()}
                                        </tr>
                                    }
                                })}
                            </thead>
                            <tbody>
                                <For
                                    each=move || state.projects.get()
                                    key=|project| (project.id.clone(), project.name.clone(), project.key.clone(), project.icon.clone(), project.color.clone())
                                    children=move |project: Project| view! { <Row project=project names=names.clone() /> }
                                />
                            </tbody>
                        </table>
                    </div>
                }
                .into_any()
            }}
        </div>
    }
}

#[component]
fn Row(project: Project, names: Vec<String>) -> impl IntoView {
    let id = project.id.clone();
    view! {
        <tr>
            <th scope="row">
                <span class="org-project">
                    <ProjectIconView icon=project.icon.clone() color=project.color.clone() />
                    <span class="org-project-name" title=project.name.clone()>{project.name.clone()}</span>
                    <span class="project-key">{project.key.clone()}</span>
                </span>
            </th>
            {names.into_iter().map(|name| view! {
                <td><Cell project_id=id.clone() project_name=project.name.clone() name=name /></td>
            }).collect_view()}
        </tr>
    }
}

#[component]
fn Cell(project_id: String, project_name: String, name: String) -> impl IntoView {
    let state = expect_context::<State>();
    let current = {
        let (project_id, name) = (project_id.clone(), name.clone());
        Memo::new(move |_| state.people.with(|people| place(people, &project_id, &name)))
    };
    let label = {
        let name = name.clone();
        move || {
            let now = current.get();
            if state.is_admin() {
                format!("{name} on {project_name}: {}. Click to make it {}.", now.title(), now.next().title())
            } else {
                format!("{name} on {project_name}: {}.", now.title())
            }
        }
    };
    let click = move |_| {
        if !state.is_admin() {
            return;
        }
        let wanted = current.get_untracked().next();
        let arguments = state.people.with_untracked(|people| with_place(people, &project_id, &name, wanted));
        // The cell shows the change at once; the reload after the call confirms it or puts it back.
        state.people.update(|people| {
            people.retain(|person| person.project_id != project_id);
            let (lead, members) = &arguments;
            let lead = (!lead.is_empty()).then(|| (lead.clone(), crate::model::ProjectRole::Lead));
            let members = members.iter().map(|member| (member.clone(), crate::model::ProjectRole::Member));
            people.extend(lead.into_iter().chain(members).map(|(name, role)| crate::model::ProjectPerson {
                project_id: project_id.clone(),
                name,
                role,
            }));
        });
        state.set_project_people(&project_id, arguments);
    };
    view! {
        <button
            type="button"
            class=move || format!("org-cell {}", current.get().css_class())
            aria-label=label.clone()
            title=label
            disabled=move || !state.is_admin()
            on:click=click
        >
            {move || match current.get() {
                Place::Lead => view! { <span class="org-mark">"★"</span>" Lead" }.into_any(),
                Place::Member => view! { <span class="org-mark">"●"</span>" Member" }.into_any(),
                Place::Off => view! { <span class="org-mark" aria-hidden="true">"·"</span> }.into_any(),
            }}
        </button>
    }
}

/// Renames someone on the team, everywhere: their link stays the same; items assigned to them, the
/// projects they're on and History follow the new name. Admins only (the server refuses others).
#[component]
pub fn RenamePerson(name: String) -> impl IntoView {
    let state = expect_context::<State>();
    let typed = RwSignal::new(name.clone());
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let input = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = input.get() {
            let _ = input.focus();
            input.select();
        }
    });
    let old = StoredValue::new(name.clone());
    let save = move || {
        let new_name = typed.get_untracked().trim().to_string();
        if busy.get_untracked() {
            return;
        }
        if new_name == old.get_value() {
            state.dialog.set(None);
            return;
        }
        busy.set(true);
        error.set(None);
        spawn_local(async move {
            let arguments = json!({ "name": old.get_value(), "new_name": new_name });
            match api::call::<Value>("rename_person", arguments).await {
                Ok(_) => {
                    state.dialog.set(None);
                    // Names are on items, projects and History: everything reloads.
                    state.reload_projects();
                    state.refresh();
                }
                Err(failed) => {
                    error.try_set(Some(failed.message));
                    busy.try_set(false);
                }
            }
        });
    };
    view! {
        <div class="overlay" on:click=move |_| state.dialog.set(None)>
            <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dialog-title" on:click=|event| event.stop_propagation()>
                <h2 id="dialog-title">{format!("Rename {name}")}</h2>
                <p class="muted">"Their link stays the same. Items assigned to them, the projects they're on, and History all follow the new name."</p>
                <label>
                    "Name"
                    <input
                        node_ref=input
                        class="dialog-input"
                        maxlength="60"
                        prop:value=move || typed.get()
                        on:input=move |event| typed.set(event_target_value(&event))
                        on:keydown=move |event: web_sys::KeyboardEvent| {
                            if event.key() == "Enter" {
                                event.prevent_default();
                                save();
                            }
                        }
                    />
                </label>
                {move || error.get().map(|message| view! { <p class="dialog-error" role="alert">{message}</p> })}
                <div class="dialog-actions">
                    <button type="button" class="button" on:click=move |_| state.dialog.set(None)>"Cancel"</button>
                    <button
                        type="button"
                        class="button primary"
                        disabled=move || busy.get() || typed.with(|typed| typed.trim().is_empty())
                        on:click=move |_| save()
                    >"Rename"</button>
                </div>
            </div>
        </div>
    }
}

/// A member's level, for an admin to change. Admins always see everything.
#[component]
fn LevelChoice(name: String) -> impl IntoView {
    let state = expect_context::<State>();
    let teammate = {
        let name = name.clone();
        move || {
            state.team.with(|team| {
                team.iter().find(|teammate| teammate.name == name).map(|teammate| (teammate.role, teammate.level))
            })
        }
    };
    let set = move |name: String, level: Level| {
        let before = state.team.get_untracked();
        state.team.update(|team| {
            if let Some(teammate) = team.iter_mut().find(|teammate| teammate.name == name) {
                teammate.level = Some(level);
            }
        });
        spawn_local(async move {
            let arguments = json!({ "name": name, "level": level.word() });
            if let Err(failed) = api::call::<Value>("set_person_level", arguments).await {
                state.team.set(before);
                state.message.set(Some(failed.message));
            }
        });
    };
    move || match teammate() {
        Some((Role::Admin, _)) => view! { <span class="muted org-admin">"Admin"</span> }.into_any(),
        Some((Role::Member, level)) => {
            let level = level.unwrap_or_default();
            let name = name.clone();
            view! {
                <select
                    class="org-level"
                    aria-label=format!("What {name} sees")
                    on:change={
                        let name = name.clone();
                        move |event| {
                            if let Some(level) = Level::from_word(&event_target_value(&event)) {
                                set(name.clone(), level);
                            }
                        }
                    }
                >
                    {Level::ALL.into_iter().map(|choice| view! {
                        <option value=choice.word() selected=choice == level>{choice.title()}</option>
                    }).collect_view()}
                </select>
            }
            .into_any()
        }
        None => ().into_any(),
    }
}

/// What this person's view shows, and the power tools they can turn on. Opened from Appearance, and
/// by itself on the first visit after their level went up.
#[component]
pub fn YourView(raised: bool) -> impl IntoView {
    let state = expect_context::<State>();
    let view_now = untrack(|| state.view());
    let close = NodeRef::<html::Button>::new();
    Effect::new(move |_| {
        if let Some(close) = close.get() {
            let _ = close.focus();
        }
    });
    let list = |lines: &'static [(&'static str, &'static str)]| {
        view! {
            <ul class="view-list">
                {lines.iter().map(|(title, text)| view! { <li><strong>{*title}</strong>" "{*text}</li> }).collect_view()}
            </ul>
        }
    };
    let (title, body) = if raised {
        (
            "New for you".to_string(),
            view! {
                <p>"Your admin turned on more of OpenBoard:"</p>
                {list(level::lines(Level::Everyday))}
            }
            .into_any(),
        )
    } else {
        let everyday = view_now.level >= Level::Everyday;
        (
            "What's in your view".to_string(),
            view! {
                {list(level::lines(Level::Basics))}
                {if everyday {
                    view! { <p>"And from Everyday:"</p>{list(level::lines(Level::Everyday))} }.into_any()
                } else {
                    view! {
                        <p class="muted">"Ask your admin for Everyday when you're ready for project tabs, labels, filters and History."</p>
                    }
                    .into_any()
                }}
            }
            .into_any(),
        )
    };
    let power = if view_now.power_tools {
        "Power tools are on:"
    } else {
        "Power tools, off for now (Appearance › Power Tools):"
    };
    view! {
        <div class="overlay" on:click=move |_| state.dialog.set(None)>
            <div class="dialog your-view" role="dialog" aria-modal="true" aria-labelledby="dialog-title" on:click=|event| event.stop_propagation()>
                <h2 id="dialog-title">{title}</h2>
                {body}
                <p>{power}</p>
                {list(level::POWER_TOOLS)}
                <p class="muted">"This changes only what you see, not what you can do."</p>
                <div class="dialog-actions">
                    <button type="button" class="button primary" node_ref=close on:click=move |_| state.dialog.set(None)>"Got It"</button>
                </div>
            </div>
        </div>
    }
}
