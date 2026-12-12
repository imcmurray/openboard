//! 🔎 Ctrl K: search work items in every project.

use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::json;

use super::State;
use crate::api;
use crate::model::Task;

const RESULT_LIMIT: u32 = 20;

#[component]
pub fn SearchPalette() -> impl IntoView {
    let state = expect_context::<State>();
    let results = RwSignal::new(Vec::<Task>::new());
    let latest = RwSignal::new(0_u64);
    let input = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = input.get() {
            let _ = input.focus();
        }
    });

    let search = move |query: String| {
        latest.update(|count| *count += 1);
        let asked = latest.get_untracked();
        if query.trim().is_empty() {
            results.set(Vec::new());
            return;
        }
        spawn_local(async move {
            let found = api::call::<Vec<Task>>("search_tasks", json!({ "query": query, "limit": RESULT_LIMIT })).await;
            if latest.get_untracked() != asked {
                return;
            }
            match found {
                Ok(found) => results.set(found),
                Err(error) => state.report(error),
            }
        });
    };
    let open = move |task: Task| {
        state.searching.set(false);
        state.open_project(task.data.project_id.clone());
        state.selected.set(Some(task.data.id));
    };

    view! {
        <div class="overlay" on:click=move |_| state.searching.set(false)>
            <div class="palette" role="dialog" aria-label="Search" on:click=|event| event.stop_propagation()>
                <input
                    node_ref=input
                    type="search"
                    placeholder="Search work items in every project"
                    on:input=move |event| search(event_target_value(&event))
                    on:keydown=move |event| if event.key() == "Enter" && let Some(first) = results.get_untracked().into_iter().next() {
                        open(first);
                    }
                />
                <ul class="results">
                    {move || results.get().into_iter().map(|task| {
                        let key = state.project_key(&task.data.project_id);
                        let label = task.display_id(&key);
                        let title = task.data.title.clone();
                        view! {
                            <li>
                                <button on:click=move |_| open(task.clone())>
                                    <span class="task-id">{label}</span>
                                    <span>{title}</span>
                                </button>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </div>
        </div>
    }
}
