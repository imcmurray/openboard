//! 👥 My work (what's assigned to you, across projects) and Team (who is doing what).

use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen::JsCast;

use super::board::{Avatar, StatusIcon, TaskSummary, fresh_style, new_highlight};
use super::{State, today};
use crate::model::{Status, Task};
use crate::team::{self, Person};
use crate::team_view::{self, DonePeriod, Part, SHOWN};

/// A task as a row that opens it in the panel, with its project's key. On the Team page
/// (`draggable`) it can be dropped on a person's card to assign it to them. A `div` and not a
/// `button`, since Firefox starts no drag on a button. `finished` adds how long ago that was.
#[component]
fn TaskRow(
    task: Task,
    #[prop(optional)] draggable: bool,
    #[prop(optional_no_strip)] finished: Option<i64>,
) -> impl IntoView {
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
            class:done-row=finished.is_some()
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
            {finished.map(|at| view! {
                <span class="row-when muted">{move || crate::time::ago(state.minute.get(), at)}</span>
            })}
        </div>
    }
}

/// The new assignee if the row being dragged were dropped on `target`'s card, or `None` when that
/// changes nothing.
fn reassignment(state: State, target: &str) -> Option<(String, String)> {
    let id = state.dragging.get_untracked()?;
    let task = state.team_tasks.with_untracked(|loaded| {
        loaded.as_ref().and_then(|loaded| loaded.tasks.iter().find(|task| task.data.id == id).cloned())
    })?;
    let assignee = state.team.with_untracked(|members| team::reassign(&task, target, members))?;
    Some((id, assignee))
}

/// Assigns the dropped row at once on the page, then tells the server (a refusal puts it back).
fn drop_on(state: State, target: &str) {
    let change = reassignment(state, target);
    state.dragging.set(None);
    state.drop_person.set(None);
    let Some((id, assignee)) = change else { return };
    state.team_tasks.update(|loaded| {
        let tasks = loaded.iter_mut().flat_map(|loaded| loaded.tasks.iter_mut());
        for task in tasks.filter(|task| task.data.id == id) {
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

/// A section of a card under a heading that collapses it. `person` is the card's name, empty for
/// Unassigned. It reads its own choices, so changing one redraws only this section.
#[component]
fn Section(
    person: String,
    part: Part,
    status: Status,
    tasks: Vec<Task>,
    period: DonePeriod,
    empty: String,
) -> impl IntoView {
    let state = expect_context::<State>();
    let total = tasks.len();
    let person = StoredValue::new(person);
    let (tasks, empty) = (StoredValue::new(tasks), StoredValue::new(empty));
    let open = Memo::new(move |_| state.team_view.with(|view| person.with_value(|person| view.is_open(person, part))));
    view! {
        <section class=format!("person-section {}", status.css_class())>
            <h3>
                <button
                    type="button"
                    class="section-toggle"
                    aria-expanded=move || open.get().to_string()
                    on:click=move |_| state.edit_team_view(|view| person.with_value(|person| view.toggle(person, part)))
                >
                    <svg class="chevron" viewBox="0 0 16 16" aria-hidden="true"><path d="M5 6l3 4 3-4" /></svg>
                    <StatusIcon status=status />
                    <span class="section-name">{team_view::heading(part, period)}</span>
                    <span class="count">{total}</span>
                </button>
            </h3>
            {move || open.get().then(|| view! { <SectionRows person=person part=part tasks=tasks empty=empty /> })}
        </section>
    }
}

/// An open section's rows: the first few, then the button that shows the rest.
#[component]
fn SectionRows(
    person: StoredValue<String>,
    part: Part,
    tasks: StoredValue<Vec<Task>>,
    empty: StoredValue<String>,
) -> impl IntoView {
    let state = expect_context::<State>();
    let total = tasks.with_value(Vec::len);
    if total == 0 {
        return view! { <p class="muted">{empty.get_value()}</p> }.into_any();
    }
    let all = Memo::new(move |_| state.team_view.with(|view| person.with_value(|person| view.shows_all(person, part))));
    let label = move || {
        person.with_value(|person| {
            let who = if person.is_empty() { "Unassigned" } else { person.as_str() };
            team_view::rows_button(total, all.get(), part, who)
        })
    };
    let toggle = move |event: web_sys::MouseEvent| {
        let button = event.current_target().and_then(|target| target.dyn_into::<web_sys::Element>().ok());
        let collapsing = all.get_untracked();
        state.edit_team_view(|view| person.with_value(|person| view.toggle_rows(person, part)));
        if let (true, Some(button)) = (collapsing, button) {
            // After the redraw, the button may have left the view.
            request_animation_frame(move || {
                let options = web_sys::ScrollIntoViewOptions::new();
                options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                button.scroll_into_view_with_scroll_into_view_options(&options);
            });
        }
    };
    view! {
        {move || {
            let shown = team_view::rows_shown(total, all.get());
            tasks.with_value(|tasks| {
                tasks
                    .iter()
                    .take(shown)
                    .cloned()
                    .map(|task| {
                        let finished = task.data.completed_at.filter(|_| part == Part::Done);
                        view! { <TaskRow task=task draggable=true finished=finished /> }
                    })
                    .collect_view()
            })
        }}
        {(total > SHOWN).then(|| view! {
            <button
                type="button"
                class="button subtle rows-button"
                aria-expanded=move || all.get().to_string()
                aria-label=move || label().map(|(_, name)| name)
                on:click=toggle
            >{move || label().map(|(text, _)| text)}</button>
        })}
    }
    .into_any()
}

#[component]
fn PersonCard(person: Person, period: DonePeriod) -> impl IntoView {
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
            <Section
                person=person.name.clone()
                part=Part::Doing
                status=Status::Doing
                tasks=person.doing
                period=period
                empty="Nothing in progress.".to_string()
            />
            <Section
                person=person.name.clone()
                part=Part::Next
                status=Status::Todo
                tasks=person.next
                period=period
                empty="Nothing to do next.".to_string()
            />
            <Section
                person=person.name.clone()
                part=Part::Done
                status=Status::Done
                tasks=person.done
                period=period
                empty=team_view::done_empty(period)
            />
        </DropZone>
    }
}

/// A switch that collapses or opens one kind of section on every card.
#[component]
fn SectionSwitch(part: Part) -> impl IntoView {
    let state = expect_context::<State>();
    let on = Memo::new(move |_| state.team_view.with(|view| view.all_open(part)));
    view! {
        <button
            type="button"
            class="button team-switch"
            role="switch"
            aria-checked=move || on.get().to_string()
            on:click=move |_| state.edit_team_view(|view| view.toggle_all(part))
        >
            // The knob's side says on or off without relying on color.
            <svg viewBox="0 0 28 16" aria-hidden="true">
                <rect x="1" y="1" width="26" height="14" rx="7" />
                <circle cx=move || if on.get() { "20" } else { "8" } cy="8" r="4" />
            </svg>
            {part.title()}
        </button>
    }
}

/// The Done period, the section switches, and Show all cards.
#[component]
fn TeamControls() -> impl IntoView {
    let state = expect_context::<State>();
    let chosen = state.team_view.with_untracked(|view| view.period);
    let all_rows = Memo::new(move |_| state.team_view.with(|view| view.all_rows()));
    view! {
        <div class="team-controls">
            <label class="team-period">
                "Done"
                <select
                    prop:value=move || state.team_view.with(|view| view.period.word())
                    on:change=move |event| {
                        if let Some(period) = DonePeriod::from_word(&event_target_value(&event)) {
                            state.choose_done_period(period);
                        }
                    }
                >
                    {DonePeriod::ALL
                        .into_iter()
                        .map(|period| view! {
                            <option value=period.word() selected={period == chosen}>{period.title()}</option>
                        })
                        .collect_view()}
                </select>
            </label>
            <div class="team-switches" role="group" aria-label="Show sections">
                {Part::SWITCHES.into_iter().map(|part| view! { <SectionSwitch part=part /> }).collect_view()}
            </div>
            <button type="button" class="button" on:click=move |_| state.edit_team_view(|view| view.toggle_all_rows())>
                {move || if all_rows.get() { "Show fewer" } else { "Show all cards" }}
            </button>
        </div>
    }
}

/// Everybody's cards, then Unassigned. Reads no choices, so changing one doesn't redraw the cards.
#[component]
fn TeamCards() -> impl IntoView {
    let state = expect_context::<State>();
    move || {
        let now = js_sys::Date::now() as i64;
        let today = today();
        let loaded = state.team_tasks.with(|loaded| {
            let loaded = loaded.as_ref()?;
            let since = loaded.period.since(now, super::month_start());
            let summary = state.team.with(|members| {
                state.activity.with(|activity| team::summary(members, &loaded.tasks, now, since, &today, activity))
            });
            Some((loaded.period, summary))
        });
        let Some((period, summary)) = loaded else {
            return view! { <p class="empty">"Loading…"</p> }.into_any();
        };
        let unassigned_done = summary.unassigned_done;
        view! {
            {summary.people.into_iter().map(|person| view! { <PersonCard person=person period=period /> }).collect_view()}
            <DropZone target=String::new() class="person unassigned">
                <header>
                    <span class="avatar empty-avatar" aria-hidden="true">"?"</span>
                    <div>
                        <h2>"Unassigned"</h2>
                        <p class="muted">"In progress or to do, and nobody has taken it."</p>
                    </div>
                </header>
                <Section
                    person=String::new()
                    part=Part::Open
                    status=Status::Todo
                    tasks=summary.unassigned
                    period=period
                    empty="Everything open has an owner.".to_string()
                />
                {(!unassigned_done.is_empty()).then(|| view! {
                    <Section
                        person=String::new()
                        part=Part::Done
                        status=Status::Done
                        tasks=unassigned_done
                        period=period
                        empty=team_view::done_empty(period)
                    />
                })}
            </DropZone>
        }
        .into_any()
    }
}

#[component]
pub fn TeamPage() -> impl IntoView {
    let state = expect_context::<State>();
    // The period on screen, which may trail the one chosen.
    let loaded = Memo::new(move |_| state.team_tasks.with(|loaded| loaded.as_ref().map(|loaded| loaded.period)));
    view! {
        <div class="team">
            <TeamControls />
            <div class="team-cards" aria-busy=move || state.team_busy().to_string()>
                <TeamCards />
            </div>
            <p class="team-note muted" role="status">{move || loaded.get().map(team_view::done_note)}</p>
        </div>
    }
}
