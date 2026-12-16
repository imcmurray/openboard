//! ✏️ The New Work Item form: every field of an item at once, like the Mac's NewTaskSheet.

use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};

use super::{Page, State, replace};
use crate::api::{self, ApiError};
use crate::board::columns;
use crate::draft::{Draft, Link, with_link_line};
use crate::filters::priority_name;
use crate::level::Feature;
use crate::model::{Edit, Kind, Label, Lane, Module, Priority, Task};
use crate::spaces::Scope;

/// What the chosen project offers.
#[derive(Clone, PartialEq)]
struct Choices {
    /// In board order.
    lanes: Vec<Lane>,
    labels: Vec<Label>,
    modules: Vec<Module>,
}

fn board_order(lanes: &[Lane]) -> Vec<Lane> {
    columns(lanes, &[]).into_iter().map(|column| column.lane).collect()
}

/// Another project's lanes, labels and modules than the one the sidebar shows.
async fn fetch_choices(project_id: &str) -> Result<Choices, ApiError> {
    let arguments = json!({ "project_id": project_id });
    Ok(Choices {
        lanes: board_order(&api::call::<Vec<Lane>>("lanes", arguments.clone()).await?),
        labels: api::call::<Vec<Label>>("labels", arguments.clone()).await?,
        modules: api::call::<Vec<Module>>("modules", arguments).await?,
    })
}

/// Sets on the created item what `create_task` doesn't take.
async fn follow_up(draft: &Draft, created: &Task) -> Result<(), ApiError> {
    let follow = draft.follow_ups(created);
    if !follow.edits.is_empty() {
        api::call::<Value>("update_task_from", created.edited_arguments(&follow.edits)).await?;
    }
    if let Some(label_ids) = follow.label_ids {
        let arguments = json!({ "task_id": created.data.id, "label_ids": label_ids });
        api::call::<Value>("set_task_labels", arguments).await?;
    }
    if let Some(assignee) = follow.assignee {
        api::call::<Value>("set_task_assignee", json!({ "id": created.data.id, "assignee": assignee })).await?;
    }
    Ok(())
}

/// Adds a checklist line for `created` to the notes of the item it is linked to, read fresh so an
/// edit made since the form opened is kept.
async fn link_back(link: &Link, created: &Task, shown: &str) -> Result<(), ApiError> {
    let tasks = api::call::<Vec<Task>>("tasks", json!({ "project_id": link.source_project_id })).await?;
    let Some(source) = tasks.into_iter().find(|task| task.data.id == link.task_id) else { return Ok(()) };
    let notes = with_link_line(&source.data.notes, shown, &created.data.title);
    api::call::<Value>("update_task_from", source.edited_arguments(&[Edit::Notes(notes)])).await?;
    Ok(())
}

/// Changes the draft, redrawing only when something differs.
fn edit(draft: RwSignal<Draft>, change: impl FnOnce(&mut Draft)) {
    let mut next = draft.get_untracked();
    change(&mut next);
    replace(draft, next);
}

#[component]
pub fn NewWorkItem(link: Option<Link>) -> impl IntoView {
    let state = expect_context::<State>();
    let on_project = state.page.get_untracked() == Page::Project;
    let first = state.projects.with_untracked(|projects| projects.first().map(|project| project.id.clone()));
    let start = state.project_id.get_untracked().filter(|_| on_project).or(first).unwrap_or_default();
    // Like the Mac, the module the board is narrowed to.
    let module = state.scope.with_untracked(|scope| match scope {
        Some(Scope::Module(id)) if on_project => Some(id.clone()),
        _ => None,
    });
    let draft = match &link {
        Some(link) => Draft::linked(link),
        None => Draft::new(&start, &[], module),
    };
    // The assignee starts as the project's lead, and follows it to another project until picked.
    let draft = RwSignal::new(draft.led_by(untrack(|| state.lead_of(&draft.project_id))));
    let link = StoredValue::new(link);
    let create_more = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let load_error = RwSignal::new(None::<String>);
    let status = RwSignal::new(String::new());
    let fetched = RwSignal::new(None::<(String, Choices)>);
    let generation = StoredValue::new(0_u64);
    let title = NodeRef::<html::Input>::new();
    let focus_title = move || {
        if let Some(input) = title.get_untracked() {
            let _ = input.focus();
        }
    };
    Effect::new(move |_| {
        if let Some(input) = title.get() {
            let _ = input.focus();
            // A linked item starts with the other item's title, selected, so typing replaces it.
            // The value is written after this runs, so it waits a frame.
            if link.with_value(Option::is_some) {
                request_animation_frame(move || input.select());
            }
        }
    });

    let project_id = Memo::new(move |_| draft.with(|draft| draft.project_id.clone()));
    let due_date = Memo::new(move |_| draft.with(|draft| draft.due_date.clone()));
    // The chosen project, when it isn't the one whose lanes the page has.
    let elsewhere = Memo::new(move |_| {
        let chosen = project_id.get();
        (state.project_id.get().as_ref() != Some(&chosen)).then_some(chosen)
    });
    // None while they load.
    let choices = Memo::new(move |_| {
        let chosen = project_id.get();
        if elsewhere.with(Option::is_some) {
            let answer = fetched.get().filter(|(id, _)| *id == chosen);
            return answer.map(|(_, found)| found);
        }
        // Just after a switch the page still holds the last project's lanes.
        state.lanes_of.with(|loaded| loaded.as_ref() == Some(&chosen)).then(|| Choices {
            lanes: board_order(&state.lanes.get()),
            labels: state.labels.get(),
            modules: state.modules.get(),
        })
    });
    Effect::new(move |_| {
        // Fetched again when the page reloads.
        state.revision.track();
        generation.update_value(|generation| *generation += 1);
        let Some(chosen) = elsewhere.get() else { return };
        let asked = generation.get_value();
        spawn_local(async move {
            let loaded = fetch_choices(&chosen).await;
            if generation.try_get_value() != Some(asked) {
                return;
            }
            match loaded {
                Ok(found) => {
                    load_error.try_set(None);
                    fetched.try_set(Some((chosen, found)));
                }
                Err(failed) => {
                    load_error.try_set(Some(failed.message));
                }
            }
        });
    });
    Effect::new(move |_| {
        let Some(found) = choices.get() else { return };
        edit(draft, |draft| *draft = draft.fitted(&found.lanes, &found.labels, &found.modules));
    });

    let cancel = move || state.dialog.set(None);
    let create = move || {
        let wanted = draft.get_untracked();
        if !wanted.can_create() || busy.get_untracked() || choices.with_untracked(Option::is_none) {
            return;
        }
        busy.set(true);
        error.set(None);
        status.set(String::new());
        let key = state.project_key(&wanted.project_id);
        spawn_local(async move {
            let arguments = json!({ "lane_id": wanted.lane_id, "title": wanted.title_to_send(), "at_top": false });
            let outcome = match api::call::<Task>("create_task", arguments).await {
                Ok(created) => {
                    let mut followed = follow_up(&wanted, &created).await;
                    if followed.is_ok()
                        && let Some(link) = link.get_value()
                    {
                        followed = link_back(&link, &created, &created.display_id(&key)).await;
                    }
                    Ok((created, followed))
                }
                Err(failed) => Err(failed),
            };
            state.refresh();
            // Cancel or Escape may have closed the dialog while this ran.
            if busy.try_get_untracked().is_none() {
                return;
            }
            busy.set(false);
            match outcome {
                Err(failed) => error.set(Some(failed.message)),
                Ok((created, Err(failed))) => {
                    let shown = created.display_id(&key);
                    error.set(Some(format!("Created {shown}, but {}", failed.message)));
                }
                Ok((created, Ok(()))) if create_more.get_untracked() => {
                    let notes = link.with_value(|link| link.as_ref().map(Link::notes)).unwrap_or_default();
                    edit(draft, |draft| *draft = Draft { notes, ..draft.cleared_for_more() });
                    status.set(format!("Created {}", created.display_id(&key)));
                }
                Ok((created, Ok(()))) => {
                    state.dialog.set(None);
                    let other = state.project_id.get_untracked().as_ref() != Some(&created.data.project_id);
                    if state.page.get_untracked() == Page::Project && other {
                        state.open_project(created.data.project_id.clone());
                    }
                    state.select_task(&created);
                    return;
                }
            }
            focus_title();
        });
    };
    let keydown = move |event: web_sys::KeyboardEvent| {
        if event.key() == "Enter" && (event.ctrl_key() || event.meta_key()) {
            event.prevent_default();
            create();
        }
    };
    let title_keydown = move |event: web_sys::KeyboardEvent| {
        if event.key() == "Enter" {
            event.prevent_default();
            // Or Ctrl+Enter would create twice.
            event.stop_propagation();
            create();
        }
    };
    let choose_project = move |event: web_sys::Event| {
        let id = event_target_value(&event);
        error.set(None);
        load_error.set(None);
        status.set(String::new());
        let lead = untrack(|| state.lead_of(&id));
        edit(draft, |draft| *draft = draft.for_project(&id, &[], &[], &[]).led_by(lead));
    };
    let blocked = move || !draft.with(Draft::can_create) || choices.with(Option::is_none) || busy.get();

    let label_boxes = move || -> Option<AnyView> {
        let labels = choices.with(|found| found.as_ref().map(|found| found.labels.clone()))?;
        if labels.is_empty() {
            return Some(view! { <span class="muted">"No labels in this project."</span> }.into_any());
        }
        let order: Vec<String> = labels.iter().map(|label| label.id.clone()).collect();
        let boxes = labels
            .into_iter()
            .map(|label| {
                let (id, checked_id, order) = (label.id.clone(), label.id, order.clone());
                view! {
                    <label class="new-item-check">
                        <input
                            type="checkbox"
                            prop:checked=move || draft.with(|draft| draft.label_ids.contains(&checked_id))
                            on:change=move |event| {
                                let checked = event_target_checked(&event);
                                edit(draft, |draft| {
                                    draft.label_ids = order
                                        .iter()
                                        .filter(|other| if **other == id { checked } else { draft.label_ids.contains(other) })
                                        .cloned()
                                        .collect();
                                });
                            }
                        />
                        <span class=format!("dot color-{}", label.color) aria-hidden="true"></span>
                        <span class="row-name">{label.name}</span>
                    </label>
                }
            })
            .collect_view();
        Some(boxes.into_any())
    };

    // Basics shows a short form: Title, Notes, Project and Assignee, the rest a click away. Labels,
    // module and type come with Everyday.
    let details = state.shows_untracked(Feature::Details);
    let more = RwSignal::new(details);
    view! {
        <div class="overlay tall" on:click=move |_| cancel()>
            <div
                class="dialog new-item-dialog"
                role="dialog"
                aria-modal="true"
                aria-label="New Work Item"
                on:click=|event| event.stop_propagation()
                on:keydown=keydown
            >
                <h2>{move || link.with_value(|link| match link {
                    Some(link) => format!("New Item Linked to {}", link.shown_id),
                    None => "New Work Item".to_string(),
                })}</h2>
                <div class="new-item-field">
                    <label for="new-item-title">"Title"</label>
                    <input
                        node_ref=title
                        id="new-item-title"
                        class="dialog-input"
                        aria-label="Title"
                        prop:value=move || draft.with(|draft| draft.title.clone())
                        on:input=move |event| edit(draft, |draft| draft.title = event_target_value(&event))
                        on:keydown=title_keydown
                    />
                </div>
                <div class="new-item-field">
                    <label for="new-item-notes">"Notes"</label>
                    <textarea
                        id="new-item-notes"
                        class="dialog-input"
                        aria-label="Notes"
                        placeholder="Notes, in Markdown"
                        prop:value=move || draft.with(|draft| draft.notes.clone())
                        on:input=move |event| edit(draft, |draft| draft.notes = event_target_value(&event))
                    ></textarea>
                </div>
                <div class="new-item-fields">
                    <div class="new-item-field">
                        <label for="new-item-project">"Project"</label>
                        <select id="new-item-project" aria-label="Project" on:change=choose_project>
                            {move || state.projects.get().into_iter().map(|project| {
                                let id = project.id.clone();
                                let selected = move || project_id.with(|chosen| *chosen == id);
                                view! { <option value=project.id prop:selected=selected>{project.name}</option> }
                            }).collect_view()}
                        </select>
                    </div>
                    <Show when=move || more.get()>
                    <div class="new-item-field">
                        <label for="new-item-status">"Status"</label>
                        <select
                            id="new-item-status"
                            aria-label="Status"
                            on:change=move |event| edit(draft, |draft| draft.lane_id = event_target_value(&event))
                        >
                            {move || choices.get().map(|found| found.lanes).unwrap_or_default().into_iter().map(|lane| {
                                let id = lane.id.clone();
                                let selected = move || draft.with(|draft| draft.lane_id == id);
                                view! { <option value=lane.id prop:selected=selected>{lane.name}</option> }
                            }).collect_view()}
                        </select>
                    </div>
                    </Show>
                    <Show when=move || details>
                    <div class="new-item-field">
                        <label for="new-item-type">"Type"</label>
                        <select
                            id="new-item-type"
                            aria-label="Type"
                            on:change=move |event| {
                                if let Some(kind) = Kind::from_word(&event_target_value(&event)) {
                                    edit(draft, |draft| draft.kind = kind);
                                }
                            }
                        >
                            {Kind::ALL.into_iter().map(|kind| {
                                let selected = move || draft.with(|draft| draft.kind == kind);
                                view! { <option value=kind.word() prop:selected=selected>{kind.title()}</option> }
                            }).collect_view()}
                        </select>
                    </div>
                    </Show>
                    <Show when=move || more.get()>
                    <div class="new-item-field">
                        <label for="new-item-priority">"Priority"</label>
                        <select
                            id="new-item-priority"
                            aria-label="Priority"
                            on:change=move |event| {
                                if let Some(priority) = Priority::from_word(&event_target_value(&event)) {
                                    edit(draft, |draft| draft.priority = priority);
                                }
                            }
                        >
                            {Priority::ALL.into_iter().map(|priority| {
                                let selected = move || draft.with(|draft| draft.priority == priority);
                                view! { <option value=priority.word() prop:selected=selected>{priority_name(priority)}</option> }
                            }).collect_view()}
                        </select>
                    </div>
                    </Show>
                    <Show when=move || more.get()>
                    <div class="new-item-field">
                        <label for="new-item-due">"Due date"</label>
                        <input
                            id="new-item-due"
                            class="dialog-input"
                            type="date"
                            aria-label="Due date"
                            prop:value=move || due_date.get()
                            on:input=move |event| edit(draft, |draft| draft.due_date = event_target_value(&event))
                        />
                    </div>
                    </Show>
                    <Show when=move || details>
                    <div class="new-item-field">
                        <label for="new-item-module">"Module"</label>
                        <select
                            id="new-item-module"
                            aria-label="Module"
                            on:change=move |event| {
                                let module = event_target_value(&event);
                                edit(draft, |draft| draft.module_id = (!module.is_empty()).then_some(module));
                            }
                        >
                            <option value="" prop:selected=move || draft.with(|draft| draft.module_id.is_none())>"None"</option>
                            {move || choices.get().map(|found| found.modules).unwrap_or_default().into_iter().map(|module| {
                                let id = module.id.clone();
                                let selected = move || draft.with(|draft| draft.module_id.as_ref() == Some(&id));
                                view! { <option value=module.id prop:selected=selected>{module.name}</option> }
                            }).collect_view()}
                        </select>
                    </div>
                    </Show>
                    <div class="new-item-field">
                        <label for="new-item-assignee">"Assignee"</label>
                        <select
                            id="new-item-assignee"
                            aria-label="Assignee"
                            on:change=move |event| edit(draft, |draft| *draft = draft.assigned(&event_target_value(&event)))
                        >
                            <option value="" prop:selected=move || draft.with(|draft| draft.assignee.is_empty())>"Nobody"</option>
                            {move || state.team.get().into_iter().map(|teammate| {
                                let name = teammate.name.clone();
                                let selected = move || draft.with(|draft| draft.assignee == name);
                                view! { <option value=teammate.name.clone() prop:selected=selected>{teammate.name.clone()}</option> }
                            }).collect_view()}
                        </select>
                    </div>
                </div>
                <Show when=move || details>
                    <div class="new-item-labels" role="group" aria-label="Labels">
                        <span class="new-item-caption" aria-hidden="true">"Labels"</span>
                        {label_boxes}
                    </div>
                </Show>
                <Show when=move || !more.get()>
                    <button type="button" class="button subtle new-item-more" on:click=move |_| more.set(true)>"More options"</button>
                </Show>
                {move || load_error.get().or_else(|| error.get()).map(|message| view! {
                    <p class="dialog-error" role="alert">{message}</p>
                })}
                <div class="dialog-actions">
                    <label class="new-item-check" class:hidden=move || !more.get()>
                        <input
                            type="checkbox"
                            prop:checked=move || create_more.get()
                            on:change=move |event| create_more.set(event_target_checked(&event))
                        />
                        "Create more"
                    </label>
                    <span class="new-item-status" role="status" aria-live="polite">{move || status.get()}</span>
                    <button type="button" class="button" on:click=move |_| cancel()>"Cancel"</button>
                    <button type="button" class="button primary" disabled=blocked on:click=move |_| create()>"Create"</button>
                </div>
            </div>
        </div>
    }
}
