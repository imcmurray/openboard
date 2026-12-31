//! 📋 The task panel: details on one tab, History (who changed what) on the other.

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use wasm_bindgen::JsCast;

use super::{State, today};
use crate::api;
use crate::cues::{DueState, due_state};
use crate::devices::{self, DeviceTasks};
use crate::level::Feature;
use crate::links::{self, Link, Relation};
use crate::markdown;
use crate::model::{Change, Edit, Kind, Priority, Task};
use crate::reminders::{self, Action};
use crate::time;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Details,
    History,
}

#[component]
pub fn TaskPanel() -> impl IntoView {
    let state = expect_context::<State>();
    let task = Memo::new(move |_| {
        let id = state.selected.get()?;
        state.find_task(&id)
    });
    let tab = RwSignal::new(Tab::Details);
    // The notes editor lives here, not in Details: Details is drawn again when the item changes
    // (any field, by anyone), and a draft kept there would be lost without a word.
    let notes = NotesEditor { editing: RwSignal::new(false), draft: RwSignal::new(String::new()) };
    // Only a different item resets it and redraws Details.
    let shown_id = Memo::new(move |_| task.with(|task| task.as_ref().map(|task| task.data.id.clone())));
    Effect::new(move |_| {
        shown_id.track();
        notes.editing.set(false);
    });
    // The Devices row's state lives here for the same reason as the notes draft.
    let device = DeviceEditor {
        saved: Memo::new(move |_| {
            task.with(|task| task.as_ref().map(|task| task.data.devices.clone()).unwrap_or_default())
        }),
        typed: RwSignal::new(String::new()),
        refusal: RwSignal::new(None),
        sending: RwSignal::new(None),
        listed: RwSignal::new(None),
        refocus: RwSignal::new(None),
    };
    // Only another item empties the box, so a change to any field leaves what is being typed.
    Effect::new(move |_| {
        shown_id.track();
        device.typed.set(String::new());
        device.refusal.set(None);
        device.sending.set(None);
        device.listed.set(None);
        device.refocus.set(None);
    });
    // A device that leaves the item takes its open list with it.
    Effect::new(move |_| {
        let names = device.saved.get();
        if device.listed.with_untracked(|listed| listed.as_ref().is_some_and(|name| !names.contains(name))) {
            device.listed.set(None);
        }
    });
    // Renaming needs the Title, which is on Details.
    Effect::new(move |_| {
        state.rename_asked.track();
        if tab.get_untracked() != Tab::Details {
            tab.set(Tab::Details);
        }
    });
    view! {
        <aside class="panel" aria-label="Work item" aria-hidden=move || state.searching.get().then_some("true") inert=move || state.searching.get()>
            {move || match task.get() {
                None => view! { <p class="empty">"This item is no longer on the board."</p> }.into_any(),
                Some(current) => {
                    let key = state.project_key(&current.data.project_id);
                    view! {
                        <header class="panel-header">
                            <span class="task-id">{current.display_id(&key)}</span>
                            <div class="segmented" role="tablist">
                                <button role="tab" class:active=move || tab.get() == Tab::Details on:click=move |_| tab.set(Tab::Details)>"Details"</button>
                                <Show when=move || state.shows(Feature::History)>
                                    <button role="tab" class:active=move || tab.get() == Tab::History on:click=move |_| tab.set(Tab::History)>"History"</button>
                                </Show>
                            </div>
                            <button class="icon" aria-label="Close" title="Close (Esc)" on:click=move |_| state.selected.set(None)>"×"</button>
                        </header>
                    }.into_any()
                }
            }}
            {move || match (shown_id.with(Option::is_some), if state.shows(Feature::History) { tab.get() } else { Tab::Details }) {
                (false, _) => ().into_any(),
                (true, Tab::Details) => view! { <Details task=task notes=notes device=device /> }.into_any(),
                (true, Tab::History) => view! { <History task=task /> }.into_any(),
            }}
        </aside>
    }
}

fn save(state: State, task: &Task, edit: Edit) {
    state.change("update_task", task.update_arguments(&edit), |_| {});
}

fn assign(state: State, task: &Task, assignee: String) {
    state.change("set_task_assignee", json!({ "id": task.data.id, "assignee": assignee }), |_| {});
}

/// The notes being edited in the panel, if any, and the unsaved text.
#[derive(Clone, Copy)]
struct NotesEditor {
    editing: RwSignal<bool>,
    draft: RwSignal<String>,
}

/// The open item's Devices row and list: the saved names, what is in the Add device box, and why
/// some of it was refused.
#[derive(Clone, Copy)]
struct DeviceEditor {
    saved: Memo<Vec<String>>,
    typed: RwSignal<String>,
    refusal: RwSignal<Option<String>>,
    /// The text being added, so Enter and then leaving the box send it once.
    sending: RwSignal<Option<String>>,
    /// The device whose list of items is open.
    listed: RwSignal<Option<String>>,
    /// A device just removed, and the one whose remove button gets focus once its chip is gone (None
    /// for the box).
    refocus: RwSignal<Option<(String, Option<String>)>>,
}

/// The Devices row of the field list. Everyone who can open the panel may change it, in every view.
#[component]
fn Device(task: Memo<Option<Task>>, editor: DeviceEditor) -> impl IntoView {
    let state = expect_context::<State>();
    let DeviceEditor { saved, typed, refusal, sending, refocus, .. } = editor;
    // The item this row was drawn for: a late blur must not add to another one.
    let item = StoredValue::new(task.with_untracked(|task| task.as_ref().map(|task| task.data.id.clone())));
    Effect::new(move |_| {
        let Some((removed, next)) = refocus.get() else { return };
        if saved.with(|names| names.contains(&removed)) {
            return;
        }
        refocus.set(None);
        // After this frame's drawing, so the chips are the ones left.
        request_animation_frame(move || {
            let Some(document) = web_sys::window().and_then(|window| window.document()) else { return };
            let element = next
                .and_then(|name| document.get_element_by_id(&format!("device-remove-{name}")))
                .or_else(|| document.get_element_by_id("device-add"));
            if let Some(Ok(element)) = element.map(|element| element.dyn_into::<web_sys::HtmlElement>()) {
                let _ = element.focus();
            }
        });
    });

    let names = RwSignal::new(Vec::<String>::new());
    Effect::new(move |_| {
        state.revision.track();
        spawn_local(async move {
            // Suggestions only: without them the box still works.
            if let Ok(loaded) = api::call::<Vec<String>>("device_names", json!({})).await {
                names.set(loaded);
            }
        });
    });

    // Adds the names in the box in one call, and leaves there the ones refused.
    let commit = move || {
        let Some(Some(id)) = item.try_get_value() else { return };
        if task.with_untracked(|task| task.as_ref().is_none_or(|task| task.data.id != id)) {
            return;
        }
        let text = typed.get_untracked();
        if sending.with_untracked(|sending| sending.as_ref() == Some(&text)) {
            return;
        }
        let read = saved.with_untracked(|saved| devices::read_typed(&text, saved));
        if refusal.with_untracked(|shown| *shown != read.refusal) {
            refusal.set(read.refusal.clone());
        }
        if read.add.is_empty() {
            typed.set(read.left);
            return;
        }
        sending.set(Some(text.clone()));
        let arguments = json!({ "id": id, "devices": read.add });
        spawn_local(async move {
            let added = api::call::<Value>("add_task_devices", arguments).await;
            // The panel may have closed or moved to another item meanwhile.
            let same = task.try_with_untracked(|task| task.as_ref().is_some_and(|task| task.data.id == id));
            if same == Some(true) && sending.try_with_untracked(|sending| sending.as_ref() == Some(&text)) == Some(true)
            {
                sending.set(None);
            }
            match added {
                Ok(_) => {
                    // What was typed since stays.
                    if same == Some(true) && typed.try_get_untracked().as_ref() == Some(&text) {
                        typed.set(read.left);
                    }
                }
                Err(error) => state.report(error),
            }
            state.refresh();
        });
    };
    // A single-line box loses or joins lines on paste, so several names are put in by hand and added.
    let paste = move |event: &web_sys::Event| {
        let clipboard = event.unchecked_ref::<web_sys::ClipboardEvent>().clipboard_data();
        let Some(pasted) = clipboard.and_then(|data| data.get_data("text/plain").ok()) else { return };
        if devices::split_names(&pasted).len() < 2 {
            return;
        }
        event.prevent_default();
        let input = event_target::<web_sys::HtmlInputElement>(event);
        // In place of the selection, as any paste.
        if input.set_range_text(&pasted.replace("\r\n", " ").replace(['\r', '\n'], " ")).is_err() {
            return;
        }
        typed.set(input.value());
        refusal.set(None);
        commit();
    };

    view! {
        <dt class="device-label">"Devices"</dt>
        <dd class="device">
            <ul class="device-chips" hidden=move || saved.with(Vec::is_empty)>
                {move || {
                    saved.get().into_iter().map(|name| view! { <DeviceChip task=task editor=editor name=name /> }).collect_view()
                }}
            </ul>
            <div class="device-add">
                <input
                    type="text"
                    id="device-add"
                    aria-label="Add device"
                    placeholder="Add device"
                    list="device-names"
                    autocomplete="off"
                    spellcheck="false"
                    aria-invalid=move || refusal.with(Option::is_some).then_some("true")
                    aria-describedby=move || refusal.with(Option::is_some).then_some("device-refusal")
                    prop:value=move || typed.get()
                    on:input=move |event| {
                        typed.set(event_target_value(&event));
                        refusal.set(None);
                    }
                    on:paste=move |event| paste(&event)
                    on:blur=move |_| commit()
                    on:keydown=move |event: web_sys::KeyboardEvent| {
                        match event.key().as_str() {
                            "Enter" => {
                                event.prevent_default();
                                commit();
                            }
                            // Empties the box and leaves, saving and closing nothing.
                            "Escape" => {
                                event.prevent_default();
                                event.stop_propagation();
                                let input = event_target::<web_sys::HtmlInputElement>(&event);
                                input.set_value("");
                                typed.set(String::new());
                                refusal.set(None);
                                input.blur().ok();
                            }
                            _ => {}
                        }
                    }
                />
                // Keeps the focus in the box, so pressing the button adds once.
                <button
                    type="button"
                    class="button subtle"
                    on:mousedown=move |event: web_sys::MouseEvent| event.prevent_default()
                    on:click=move |_| commit()
                >"Add"</button>
            </div>
            <datalist id="device-names">
                {move || {
                    let mut suggested = names.get();
                    saved.with(|saved| suggested.retain(|name| !saved.contains(name)));
                    suggested.into_iter().map(|name| view! { <option value=name></option> }).collect_view()
                }}
            </datalist>
            {move || refusal.get().map(|message| view! {
                <p id="device-refusal" class="device-refusal" role="alert">{message}</p>
            })}
        </dd>
    }
}

/// One device on the item: its name, which opens or closes its list, its type, and a remove button.
#[component]
fn DeviceChip(task: Memo<Option<Task>>, editor: DeviceEditor, name: String) -> impl IntoView {
    let state = expect_context::<State>();
    let DeviceEditor { saved, listed, refocus, .. } = editor;
    let shown = name.clone();
    let full_name = name.clone();
    let expanded = name.clone();
    let toggled = name.clone();
    let typed_by = name.clone();
    let button_id = format!("device-remove-{name}");
    let label = format!("Remove {name}");
    let remove = move |_: web_sys::MouseEvent| {
        let Some(id) = task.with_untracked(|task| task.as_ref().map(|task| task.data.id.clone())) else { return };
        if listed.with_untracked(|listed| listed.as_ref() == Some(&name)) {
            listed.set(None);
        }
        // The next chip's remove button gets focus, else the previous one's, else the box.
        let next = saved.with_untracked(|names| {
            let at = names.iter().position(|other| *other == name)?;
            names.get(at + 1).or_else(|| at.checked_sub(1).and_then(|before| names.get(before))).cloned()
        });
        let arguments = json!({ "id": id, "device": name });
        let removed = name.clone();
        state.change("remove_task_device", arguments, move |_| {
            if task.try_with_untracked(|task| task.as_ref().is_some_and(|task| task.data.id == id)) == Some(true) {
                refocus.set(Some((removed, next)));
            }
        });
    };

    view! {
        <li class="device-chip">
            <button
                type="button"
                class="device-name"
                title=full_name
                aria-expanded=move || listed.with(|listed| listed.as_ref() == Some(&expanded)).to_string()
                aria-controls="device-items"
                on:click=move |_| {
                    listed.update(|listed| {
                        *listed = (listed.as_ref() != Some(&toggled)).then(|| toggled.clone());
                    });
                }
            >{shown}</button>
            {move || {
                let types = state.device_types();
                devices::type_of(&types, &typed_by).map(str::to_string).map(|kind| {
                    let full_type = kind.clone();
                    view! { <span class="chip device-type" title=full_type><span class="chip-text">{kind}</span></span> }
                })
            }}
            <button type="button" class="icon device-remove" id=button_id aria-label=label.clone() title=label on:click=remove>"×"</button>
        </li>
    }
}

/// The other items for one of the open item's devices, open and closed, while its list is open.
#[component]
fn DeviceItems(task: Memo<Option<Task>>, editor: DeviceEditor) -> impl IntoView {
    let state = expect_context::<State>();
    let DeviceEditor { listed, .. } = editor;
    let shown_id = Memo::new(move |_| task.with(|task| task.as_ref().map(|task| task.data.id.clone())));
    // What was loaded, with the item it was loaded for.
    let found = RwSignal::new(None::<(String, DeviceTasks)>);
    Effect::new(move |_| {
        state.revision.track();
        let device = listed.get();
        let Some(id) = shown_id.get() else { return };
        let Some(device) = device else { return };
        spawn_local(async move {
            let arguments = json!({ "device": device, "except": id });
            match api::call::<DeviceTasks>("device_tasks", arguments).await {
                Ok(loaded) => {
                    // An answer for an item or device no longer shown is dropped.
                    let current = task.try_with_untracked(|task| task.as_ref().is_some_and(|task| task.data.id == id));
                    let open = listed.try_with_untracked(|listed| listed.as_ref() == Some(&loaded.device));
                    if current == Some(true) && open == Some(true) {
                        found.set(Some((id, loaded)));
                    }
                }
                Err(error) => state.report(error),
            }
        });
    });

    view! {
        <section id="device-items" class="device-items" hidden=move || listed.with(Option::is_none)>
            <h3>{move || format!("Other items for {}", listed.get().unwrap_or_default())}</h3>
            {move || {
                let device = listed.get();
                let id = shown_id.get();
                let loaded = found
                    .get()
                    .filter(|(item, loaded)| Some(item) == id.as_ref() && Some(&loaded.device) == device.as_ref());
                let Some((_, loaded)) = loaded else {
                    return view! { <p class="muted">"Loading…"</p> }.into_any();
                };
                if loaded.tasks.is_empty() {
                    return view! { <p class="muted">"No other items for this device."</p> }.into_any();
                }
                view! {
                    <p class="muted">{devices::counts_text(loaded.open, loaded.done)}</p>
                    <ul>
                        {loaded.tasks.into_iter().map(|other| {
                            let shown = other.display_id(&state.project_key(&other.data.project_id));
                            let title = other.data.title.clone();
                            let status = other.data.status.title();
                            let at = other.data.created_at;
                            let created = time::local_date(at, super::timezone_offset(at));
                            view! {
                                <li>
                                    <button type="button" class="device-item" on:click=move |_| state.show_task(&other)>
                                        <span class="task-id">{shown}</span>
                                        <span class="device-item-title">{title}</span>
                                        <span class="device-item-meta muted">{format!("{status} · {created}")}</span>
                                    </button>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn Details(task: Memo<Option<Task>>, notes: NotesEditor, device: DeviceEditor) -> impl IntoView {
    let state = expect_context::<State>();
    let current = move || task.get().expect("Details shows only while a task is selected.");
    let NotesEditor { editing: editing_notes, draft } = notes;

    view! {
        <div class="details">
            <input
                class="title-field"
                aria-label="Title"
                prop:value=move || current().data.title
                on:change=move |event| {
                    let title = event_target_value(&event);
                    let task = current();
                    if title.trim().is_empty() || title == task.data.title { return; }
                    save(state, &task, Edit::Title(title));
                }
                on:keydown=move |event| {
                    let field = event_target::<web_sys::HtmlInputElement>(&event);
                    match event.key().as_str() {
                        "Enter" => { field.blur().ok(); }
                        // Escape puts the saved title back, so leaving the field changes nothing.
                        "Escape" => field.set_value(&current().data.title),
                        _ => {}
                    }
                }
            />
            <dl class="fields">
                <dt>"Assignee"</dt>
                <dd class="assignee">
                    <select aria-label="Assignee" on:change=move |event| {
                        assign(state, &current(), event_target_value(&event));
                    }>
                        {move || {
                            let chosen = current().data.assignee;
                            let mut names: Vec<String> = state.team.get().into_iter().map(|teammate| teammate.name).collect();
                            if !chosen.is_empty() && !names.contains(&chosen) {
                                names.push(chosen.clone());
                            }
                            view! {
                                <option value="" prop:selected=chosen.is_empty()>"Nobody"</option>
                                {names.into_iter().map(|name| {
                                    let selected = name == chosen;
                                    view! { <option value=name.clone() prop:selected=selected>{name.clone()}</option> }
                                }).collect_view()}
                            }
                        }}
                    </select>
                    {move || {
                        let me = state.my_name();
                        (current().data.assignee != me).then(|| view! {
                            <button class="button subtle" on:click=move |_| assign(state, &current(), me.clone())>"Assign to me"</button>
                        })
                    }}
                </dd>
                <dt>"Lane"</dt>
                <dd>
                    <select aria-label="Lane" on:change=move |event| {
                        let lane_id = event_target_value(&event);
                        let task = current();
                        let index = state.tasks.with_untracked(|tasks| tasks.iter().filter(|other| other.data.lane_id == lane_id && other.data.id != task.data.id).count());
                        state.change("move_task", json!({ "id": task.data.id, "lane_id": lane_id, "index": index }), |_| {});
                    }>
                        {move || {
                            let lane_id = current().data.lane_id;
                            state.lanes.get().into_iter().map(|lane| {
                                let selected = lane.id == lane_id;
                                view! { <option value=lane.id prop:selected=selected>{lane.name}</option> }
                            }).collect_view()
                        }}
                    </select>
                </dd>
                <dt>"Priority"</dt>
                <dd>
                    <select aria-label="Priority" on:change=move |event| {
                        if let Some(priority) = Priority::from_word(&event_target_value(&event)) {
                            save(state, &current(), Edit::Priority(priority));
                        }
                    }>
                        {move || {
                            let chosen = current().data.priority;
                            Priority::ALL.into_iter().map(|priority| view! {
                                <option value=priority.word() prop:selected=priority == chosen>{crate::filters::priority_name(priority)}</option>
                            }).collect_view()
                        }}
                    </select>
                </dd>
                <Show when=move || state.shows(Feature::Details)>
                <dt>"Type"</dt>
                <dd>
                    <select aria-label="Type" on:change=move |event| {
                        if let Some(kind) = Kind::from_word(&event_target_value(&event)) {
                            save(state, &current(), Edit::Kind(kind));
                        }
                    }>
                        {move || {
                            let chosen = current().data.kind;
                            Kind::ALL.into_iter().map(|kind| view! {
                                <option value=kind.word() prop:selected=kind == chosen>{kind.title()}</option>
                            }).collect_view()
                        }}
                    </select>
                </dd>
                </Show>
                <dt>"Due"</dt>
                <dd class="due-field">
                    <input
                        type="date"
                        aria-label="Due date"
                        prop:value=move || current().data.due_date.unwrap_or_default()
                        on:change=move |event| {
                            let due = event_target_value(&event);
                            save(state, &current(), Edit::Due((!due.is_empty()).then_some(due)));
                        }
                    />
                    {move || {
                        let data = current().data;
                        match due_state(data.due_date.as_deref(), data.status, &today()) {
                            DueState::Overdue => Some(view! { <span class="due-cue overdue">"Overdue"</span> }.into_any()),
                            DueState::Today => Some(view! { <span class="due-cue today">"Due today"</span> }.into_any()),
                            DueState::Plain | DueState::None => None,
                        }
                    }}
                </dd>
                <Device task=task editor=device />
                <Show when=move || state.shows(Feature::Details)>
                <dt>"Module"</dt>
                <dd>
                    <select aria-label="Module" on:change=move |event| {
                        let module = event_target_value(&event);
                        save(state, &current(), Edit::Module((!module.is_empty()).then_some(module)));
                    }>
                        {move || {
                            let chosen = current().data.module_id.unwrap_or_default();
                            let none = chosen.is_empty();
                            view! {
                                <option value="" prop:selected=none>"None"</option>
                                {state.modules.get().into_iter().map(|module| {
                                    let selected = module.id == chosen;
                                    view! { <option value=module.id prop:selected=selected>{module.name}</option> }
                                }).collect_view()}
                            }
                        }}
                    </select>
                </dd>
                </Show>
            </dl>
            <DeviceItems task=task editor=device />
            <Show when=move || state.shows(Feature::Details)>
            <div class="labels">
                {move || {
                    let task = current();
                    let labels = state.labels.get();
                    if labels.is_empty() {
                        return view! { <span class="muted">"No labels in this project."</span> }.into_any();
                    }
                    labels.into_iter().map(|label| {
                        let on = task.data.label_ids.contains(&label.id);
                        let task_id = task.data.id.clone();
                        let current_ids = task.data.label_ids.clone();
                        let label_id = label.id.clone();
                        view! {
                            <button
                                class=format!("chip label toggle color-{}", label.color)
                                class:on=on
                                aria-pressed=on.to_string()
                                on:click=move |_| {
                                    let label_ids: Vec<String> = if on {
                                        current_ids.iter().filter(|id| **id != label_id).cloned().collect()
                                    } else {
                                        current_ids.iter().cloned().chain([label_id.clone()]).collect()
                                    };
                                    state.change("set_task_labels", json!({ "task_id": task_id, "label_ids": label_ids }), |_| {});
                                }
                            >{label.name}</button>
                        }
                    }).collect_view().into_any()
                }}
            </div>
            </Show>
            <Links task=task />
            <Reminder task=task />
            <section class="notes">
                <header>
                    <h3>"Notes"</h3>
                    {move || if editing_notes.get() {
                        view! {
                            <button class="button subtle" on:click=move |_| editing_notes.set(false)>"Cancel"</button>
                            <button class="button primary" on:click=move |_| {
                                editing_notes.set(false);
                                let task = current();
                                let notes = draft.get_untracked();
                                if notes != task.data.notes {
                                    save(state, &task, Edit::Notes(notes));
                                }
                            }>"Save"</button>
                        }.into_any()
                    } else {
                        view! {
                            <button class="button subtle" on:click=move |_| {
                                draft.set(current().data.notes);
                                editing_notes.set(true);
                            }>"Edit"</button>
                        }.into_any()
                    }}
                </header>
                {move || if editing_notes.get() {
                    view! {
                        <textarea
                            class="notes-editor"
                            aria-label="Notes (Markdown)"
                            placeholder="Markdown: ## headings, - lists, - [ ] checklists, **bold**"
                            prop:value=move || draft.get_untracked()
                            on:input=move |event| draft.set(event_target_value(&event))
                        ></textarea>
                    }.into_any()
                } else {
                    let notes = current().data.notes;
                    if notes.trim().is_empty() {
                        view! { <p class="muted">"No notes."</p> }.into_any()
                    } else {
                        let keys: Vec<String> = state.projects.with(|projects| projects.iter().map(|project| project.key.clone()).collect());
                        let html = markdown::to_html(&notes, &keys);
                        view! { <div class="markdown" on:click=move |event| notes_click(state, &current(), &event) inner_html=html></div> }.into_any()
                    }
                }}
            </section>
            <footer class="panel-actions">
                <span class="muted">{move || format!("Created {}", { let at = current().data.created_at; time::local_date(at, super::timezone_offset(at)) })}</span>
                <button class="button subtle" on:click=move |_| {
                    let task = current();
                    state.selected.set(None);
                    state.change("archive_task", json!({ "id": task.data.id }), |_| {});
                }>"Archive"</button>
            </footer>
        </div>
    }
}

/// A click in the shown notes: an item id opens that item, and a checklist box ticks or unticks
/// its line, which History records. The box keeps its look until the saved notes draw it again.
fn notes_click(state: State, task: &Task, event: &web_sys::MouseEvent) {
    let Some(target) = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok()) else { return };
    if let Ok(Some(link)) = target.closest("a.task-ref") {
        // With a modifier it stays a link to the project, for a new tab or window.
        if event.ctrl_key() || event.meta_key() || event.shift_key() || event.alt_key() {
            return;
        }
        event.prevent_default();
        if let Some(id) = link.get_attribute("data-task") {
            state.open_reference(id);
        }
        return;
    }
    let Some(input) = target.dyn_ref::<web_sys::HtmlInputElement>() else { return };
    let Some(line) = input.get_attribute("data-line").and_then(|line| line.parse::<usize>().ok()) else { return };
    let checked = input.checked();
    event.prevent_default();
    let Some(expected) = task.data.notes.split('\n').nth(line) else { return };
    let arguments = json!({ "id": task.data.id, "line": line, "expected": expected, "checked": checked });
    state.change("set_checklist_item", arguments, |_| {});
}

#[component]
fn History(task: Memo<Option<Task>>) -> impl IntoView {
    let state = expect_context::<State>();
    let changes = RwSignal::new(None::<Vec<Change>>);
    Effect::new(move |_| {
        state.revision.track();
        let Some(task_id) = task.with(|task| task.as_ref().map(|task| task.data.id.clone())) else { return };
        spawn_local(async move {
            match api::call::<Vec<Change>>("task_history", json!({ "task_id": task_id })).await {
                Ok(loaded) => changes.set(Some(loaded)),
                Err(error) => state.report(error),
            }
        });
    });
    view! {
        <ol class="history">
            {move || {
                let now = js_sys::Date::now() as i64;
                match changes.get() {
                    None => view! { <li class="muted">"Loading…"</li> }.into_any(),
                    Some(changes) if changes.is_empty() => view! { <li class="muted">"No changes yet."</li> }.into_any(),
                    Some(changes) => {
                        let undo = crate::model::undoable(&changes);
                        changes.into_iter().zip(undo).map(|(change, undo)| {
                            let seq = change.seq;
                            view! {
                                <li>
                                    <span class="what">{change.describe()}</span>
                                    <span class="history-meta">
                                        <span class="muted">{format!("{} · {}", change.who(), super::relative_time(now, change.at))}</span>
                                        {undo.then(|| view! {
                                            <button
                                                type="button"
                                                class="history-undo"
                                                title="Put this back as it was before this change"
                                                on:click=move |_| {
                                                    let Some(task_id) = task.with_untracked(|task| task.as_ref().map(|task| task.data.id.clone())) else { return };
                                                    state.change("revert_change", json!({ "task_id": task_id, "seq": seq }), |_| {});
                                                }
                                            >"Undo"</button>
                                        })}
                                    </span>
                                </li>
                            }
                        }).collect_view().into_any()
                    }
                }
            }}
        </ol>
    }
}

/// The item's reminder: set, change or clear it where the level shows Reminders; elsewhere it reads as
/// one line, and only when there is one.
#[component]
fn Reminder(task: Memo<Option<Task>>) -> impl IntoView {
    let state = expect_context::<State>();
    let task_id = move || task.with(|task| task.as_ref().map(|task| task.data.id.clone()));
    let existing = Memo::new(move |_| {
        let id = task_id()?;
        state.reminders.with(|reminders| reminders::for_task(reminders, &id).cloned())
    });
    let has = Memo::new(move |_| existing.with(Option::is_some));
    let date = RwSignal::new(String::new());
    let person = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let chosen = RwSignal::new(Action::Remind);
    let repeat = RwSignal::new(0_u32);
    // The form starts from the item's reminder, and follows it when it changes.
    Effect::new(move |_| match existing.get() {
        Some(reminder) => {
            date.set(reminder.remind_on);
            person.set(reminder.person);
            note.set(reminder.note);
            chosen.set(reminder.action);
            repeat.set(reminder.repeat_months);
        }
        None => {
            date.set(String::new());
            person.set(state.my_name());
            note.set(String::new());
            chosen.set(Action::Remind);
            repeat.set(0);
        }
    });
    let save_reminder = move || {
        let Some(id) = task_id() else { return };
        let remind_on = date.get_untracked();
        if remind_on.is_empty() {
            state.notify("Pick a date for the reminder.".to_string());
            return;
        }
        let arguments = json!({
            "task_id": id,
            "remind_on": remind_on,
            "person": person.get_untracked(),
            "note": note.get_untracked(),
            "action": reminders::action_word(chosen.get_untracked()),
            "repeat_months": repeat.get_untracked(),
        });
        state.change("set_reminder", arguments, |_| {});
    };
    let form = move || {
        let people = {
            let mut names: Vec<String> = state.team.get().into_iter().map(|teammate| teammate.name).collect();
            let current = existing.with_untracked(|reminder| reminder.as_ref().map(|reminder| reminder.person.clone()));
            if let Some(current) = current.filter(|name| !names.contains(name)) {
                names.push(current);
            }
            names
        };
        let mut repeats: Vec<(String, u32)> =
            reminders::REPEATS.iter().map(|(label, months)| ((*label).to_string(), *months)).collect();
        let odd = repeat.get_untracked();
        if repeats.iter().all(|(_, months)| *months != odd) {
            repeats.push((reminders::repeat_label(odd), odd));
        }
        view! {
            <form class="reminder-form" on:submit=move |event| { event.prevent_default(); save_reminder(); }>
                <div class="reminder-picks" role="group" aria-label="Quick dates">
                    {reminders::QUICK_PICKS.into_iter().map(|(label, months)| view! {
                        <button type="button" class="button subtle" on:click=move |_| {
                            if let Some(picked) = reminders::add_months(&today(), months) {
                                date.set(picked);
                            }
                        }>{label}</button>
                    }).collect_view()}
                </div>
                <label class="reminder-field">
                    <span>"Date"</span>
                    <input type="date" prop:value=move || date.get() on:input=move |event| date.set(event_target_value(&event)) />
                </label>
                <label class="reminder-field">
                    <span>"For"</span>
                    <select on:change=move |event| person.set(event_target_value(&event))>
                        {people.into_iter().map(|name| {
                            let mine = name.clone();
                            let value = name.clone();
                            view! { <option value=value prop:selected=move || person.get() == mine>{name}</option> }
                        }).collect_view()}
                    </select>
                </label>
                <label class="reminder-field">
                    <span>"Label"</span>
                    <input
                        type="text"
                        maxlength="200"
                        prop:value=move || note.get()
                        on:input=move |event| note.set(event_target_value(&event))
                    />
                </label>
                <div class="reminder-actions" role="radiogroup" aria-label="When it comes">
                    {Action::ALL.into_iter().map(|choice| view! {
                        <label class="reminder-action">
                            <input
                                type="radio"
                                name="reminder-action"
                                prop:checked=move || chosen.get() == choice
                                on:change=move |_| chosen.set(choice)
                            />
                            <span>{reminders::action_label(choice)}</span>
                        </label>
                    }).collect_view()}
                </div>
                <label class="reminder-field">
                    <span>"Repeat every"</span>
                    <select on:change=move |event| repeat.set(event_target_value(&event).parse().unwrap_or(0))>
                        {repeats.into_iter().map(|(label, months)| view! {
                            <option value=months.to_string() prop:selected=move || repeat.get() == months>{label}</option>
                        }).collect_view()}
                    </select>
                </label>
                <div class="reminder-buttons">
                    <button type="submit" class="button primary">"Save"</button>
                    <Show when=move || has.get()>
                        <button type="button" class="button subtle" on:click=move |_| {
                            if let Some(id) = task_id() {
                                state.change("clear_reminder", json!({ "task_id": id }), |_| {});
                            }
                        }>"Clear"</button>
                    </Show>
                </div>
            </form>
        }
    };
    let came = move || {
        let reminder =
            existing.get().filter(|reminder| !reminders::fired(std::slice::from_ref(reminder)).is_empty())?;
        let at = reminder.last_fired_at?;
        Some(view! {
            <p class="reminder-came">{format!("The reminder came on {}.", time::local_date(at, super::timezone_offset(at)))}</p>
        })
    };
    // Every item opens with the section closed; nothing is saved or sent by opening it.
    let open = RwSignal::new(false);
    let typed = RwSignal::new(String::new());
    let item_id = Memo::new(move |_| task_id());
    Effect::new(move |_| {
        item_id.track();
        open.set(false);
        typed.set(String::new());
    });
    let add_note = move || {
        let Some(id) = task_id() else { return };
        let body = typed.get_untracked();
        if body.trim().is_empty() {
            return;
        }
        if !has.get_untracked() {
            state.notify("Save a reminder first, then add notes.".to_string());
            return;
        }
        state.change("add_reminder_note", json!({ "task_id": id, "body": body }), move |_| typed.set(String::new()));
    };
    let due = move || existing.with(|reminder| reminder.as_ref().is_some_and(reminders::is_due));
    let errored = move || existing.with(|reminder| reminder.as_ref().is_some_and(|r| r.last_error.is_some()));
    view! {
        <section class="reminder-section">
            <h3 class="reminder-heading">
                <button
                    type="button"
                    class="reminder-toggle"
                    aria-expanded=move || open.get().to_string()
                    aria-controls="reminder-body"
                    on:click=move |_| open.update(|open| *open = !*open)
                >
                    <span class="reminder-toggle-text">{move || existing.with(|reminder| reminders::summary(reminder.as_ref()))}</span>
                    <Show when=due><span class="chip reminder-due">"Due"</span></Show>
                    <Show when=errored><span class="chip reminder-error">"Error"</span></Show>
                </button>
            </h3>
            <div id="reminder-body" class="reminder-body" hidden=move || !open.get()>
                {move || {
                    if state.shows(Feature::Reminders) {
                        view! {
                            {came}
                            {form()}
                            <ReminderNotes existing=existing deletable=true />
                            <div class="reminder-note-add">
                                <input
                                    type="text"
                                    aria-label="New note"
                                    maxlength="500"
                                    placeholder="Add a note"
                                    prop:value=move || typed.get()
                                    on:input=move |event| typed.set(event_target_value(&event))
                                    on:keydown=move |event: web_sys::KeyboardEvent| {
                                        if event.key() == "Enter" {
                                            event.prevent_default();
                                            add_note();
                                        }
                                    }
                                />
                                <button type="button" class="button" on:click=move |_| add_note()>"Add note"</button>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            {move || if has.get() {
                                view! {
                                    <p class="reminder-summary">{move || existing.get().map(|reminder| reminders::description(&reminder))}</p>
                                    {came}
                                    <ReminderNotes existing=existing deletable=false />
                                }.into_any()
                            } else {
                                view! { <p class="muted">"No reminder."</p> }.into_any()
                            }}
                        }.into_any()
                    }
                }}
            </div>
        </section>
    }
}

/// A reminder's notes, newest first: the note, who wrote it and when. Only the author (or an admin)
/// gets a delete button, and only where the view can change reminders.
#[component]
fn ReminderNotes(existing: Memo<Option<reminders::Reminder>>, deletable: bool) -> impl IntoView {
    let state = expect_context::<State>();
    move || {
        let notes = existing.with(|reminder| reminder.as_ref().map(|reminder| reminder.notes.clone()));
        let notes = notes.unwrap_or_default();
        if notes.is_empty() {
            return match existing.with(Option::is_some) {
                true => view! { <p class="muted reminder-no-notes">"No notes yet."</p> }.into_any(),
                false => ().into_any(),
            };
        }
        let me = state.my_name();
        let admin = state.is_admin();
        view! {
            <ul class="reminder-notes">
                {notes.into_iter().map(|note| {
                    let delete = (deletable && reminders::can_delete_note(&note, &me, admin)).then(|| {
                        let id = note.id.clone();
                        view! {
                            <button
                                type="button"
                                class="reminder-note-delete"
                                aria-label="Delete note"
                                title="Delete note"
                                on:click=move |_| state.change("delete_reminder_note", json!({ "id": id }), |_| {})
                            >"×"</button>
                        }
                    });
                    let at = note.created_at;
                    view! {
                        <li>
                            <span class="reminder-note-body">{note.body.clone()}</span>
                            <span class="reminder-note-meta muted">
                                {note.author.clone()}" · "{time::local_date(at, super::timezone_offset(at))}
                            </span>
                            {delete}
                        </li>
                    }
                }).collect_view()}
            </ul>
        }
        .into_any()
    }
}

/// The item's links: items it blocks or waits on, related items, and evidence. Everyone sees them;
/// adding and removing them comes with the view that has Create Linked Item.
#[component]
fn Links(task: Memo<Option<Task>>) -> impl IntoView {
    let state = expect_context::<State>();
    let links = RwSignal::new(Vec::<Link>::new());
    let task_id = move || task.with(|task| task.as_ref().map(|task| task.data.id.clone()));
    Effect::new(move |_| {
        state.revision.track();
        let Some(task_id) = task_id() else { return };
        spawn_local(async move {
            match api::call::<Vec<Link>>("item_links", json!({ "task_id": task_id })).await {
                Ok(loaded) => links.set(loaded),
                Err(error) => state.report(error),
            }
        });
    });
    let editable = move || state.shows(Feature::LinkedItems);
    let relation = RwSignal::new(Relation::Blocks);
    let typed = RwSignal::new(String::new());
    let add = move || {
        let Some(this) = task_id() else { return };
        let text = typed.get_untracked();
        if text.trim().is_empty() {
            return;
        }
        let chosen = relation.get_untracked();
        if chosen == Relation::Evidence {
            state.change("create_item_link", links::arguments(chosen, &this, &text), move |_| typed.set(String::new()));
            return;
        }
        let Some(wanted) = links::item_id(&text) else {
            state.notify(format!("“{}” isn't an item id. Type one like WEB-12.", text.trim()));
            return;
        };
        let named =
            move |candidate: &Task| candidate.display_id(&state.project_key(&candidate.data.project_id)) == wanted;
        let link_to = move |other: &Task| {
            state.change("create_item_link", links::arguments(chosen, &this, &other.data.id), move |_| {
                typed.set(String::new())
            });
        };
        let loaded =
            state.tasks.with_untracked(|tasks| tasks.iter().find(|candidate| named(candidate)).cloned()).or_else(
                || state.all_tasks.with_untracked(|tasks| tasks.iter().find(|candidate| named(candidate)).cloned()),
            );
        if let Some(other) = loaded {
            link_to(&other);
            return;
        }
        let query = links::item_id(&text).unwrap_or_default();
        spawn_local(async move {
            match api::call::<Vec<Task>>("search_tasks", json!({ "query": query, "limit": 20 })).await {
                Ok(found) => match found.iter().find(|candidate| named(candidate)) {
                    Some(other) => link_to(other),
                    None => state.notify(format!("{query} isn't open. It may be archived or not exist.")),
                },
                Err(error) => state.report(error),
            }
        });
    };
    view! {
        <Show when=move || editable() || links.with(|links| !links.is_empty())>
            <section class="links">
                <h3>"Links"</h3>
                <ul>
                    {move || {
                        let Some(this) = task_id() else { return ().into_any() };
                        links::rows(&links.get(), &this).into_iter().map(|row| {
                            let link_id = row.id.clone();
                            let target = match (&row.other, &row.reference) {
                                (Some(other), _) => match state.find_task(other) {
                                    Some(other) => {
                                        let shown = other.display_id(&state.project_key(&other.data.project_id));
                                        let opened = shown.clone();
                                        view! {
                                            <a class="task-ref" href="#" on:click=move |event| {
                                                event.prevent_default();
                                                state.open_reference(opened.clone());
                                            }>{shown}</a>
                                            " "
                                            <span class="link-title">{other.data.title.clone()}</span>
                                        }.into_any()
                                    }
                                    None => view! { <span class="muted">"An item that's archived or not loaded"</span> }.into_any(),
                                },
                                (None, Some(reference)) => match links::href(reference) {
                                    Some(href) => view! {
                                        <a class="link-ref" href=href.to_string() target="_blank" rel="noopener noreferrer">{reference.clone()}</a>
                                    }.into_any(),
                                    None => view! { <code class="link-ref">{reference.clone()}</code> }.into_any(),
                                },
                                (None, None) => ().into_any(),
                            };
                            view! {
                                <li>
                                    <span class=format!("link-kind {}", row.relation.word())>{row.relation.title()}</span>
                                    <span class="link-target">{target}</span>
                                    {editable().then(|| view! {
                                        <button class="icon link-remove" aria-label="Remove link" title="Remove link" on:click=move |_| {
                                            state.change("delete_item_link", json!({ "id": link_id }), |_| {});
                                        }>"×"</button>
                                    })}
                                </li>
                            }
                        }).collect_view().into_any()
                    }}
                </ul>
                <Show when=editable>
                    <form class="link-add" on:submit=move |event| { event.prevent_default(); add(); }>
                        <select aria-label="Link type" on:change=move |event| {
                            if let Some(chosen) = Relation::from_word(&event_target_value(&event)) {
                                relation.set(chosen);
                            }
                        }>
                            {Relation::ALL.into_iter().map(|choice| view! {
                                <option value=choice.word() prop:selected=move || relation.get() == choice>{choice.title()}</option>
                            }).collect_view()}
                        </select>
                        <input
                            aria-label="Link to"
                            placeholder=move || relation.get().placeholder()
                            prop:value=move || typed.get()
                            on:input=move |event| typed.set(event_target_value(&event))
                        />
                        <button class="button subtle" type="submit">"Add"</button>
                    </form>
                </Show>
            </section>
        </Show>
    }
}
