//! 🧭 Organization: who leads and works on each project, as one grid of projects by people. Admins
//! click a cell to change it (not on it → member → lead); everyone else sees it read-only. For
//! organizing only: nobody sees more or less for it.

use leptos::prelude::*;

use super::State;
use super::sidebar::ProjectIconView;
use crate::model::Project;
use crate::org::{Place, place, with_place};
use crate::team::initials;

#[component]
pub fn OrganizationPage() -> impl IntoView {
    let state = expect_context::<State>();
    let note = move || {
        if state.is_admin() {
            "Who leads and works on each project. Click a cell to change it: not on it, member, lead. A project \
             has one lead; new work items there start assigned to them. Everyone still sees every project."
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
                                    {names.iter().map(|name| view! {
                                        <th scope="col">
                                            <span class="org-person">
                                                <span class="avatar" aria-hidden="true">{initials(name)}</span>
                                                <span>{name.clone()}</span>
                                            </span>
                                        </th>
                                    }).collect_view()}
                                </tr>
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
