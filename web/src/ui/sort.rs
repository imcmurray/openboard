//! ↕️ The header's Sort control, the hint a drag shows while sorted, and the stored choice.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use leptos::html;
use leptos::prelude::*;

use super::{MenuKind, State, sidebar};
use crate::sort::{SORT_KEY, Sort};

/// How long the hint stays.
const HINT_SECONDS: u64 = 6;

/// The stored choice; Manual order when storage can't be read.
pub(super) fn stored_sort() -> Sort {
    let stored = sidebar::storage().and_then(|storage| storage.get_item(SORT_KEY).ok().flatten());
    Sort::from_stored(stored.as_deref())
}

pub(super) fn store_sort(sort: Sort) {
    if let Some(storage) = sidebar::storage() {
        let _ = storage.set_item(SORT_KEY, sort.word());
    }
}

/// Shows the hint, or starts its time again.
pub(super) fn show_hint(state: State) {
    // Never reused, so an older timer can't hide a newer hint, even after Dismiss.
    static SHOWINGS: AtomicU64 = AtomicU64::new(0);
    let number = SHOWINGS.fetch_add(1, Ordering::Relaxed);
    state.sort_hint.set(Some(number));
    set_timeout(
        move || {
            if state.sort_hint.get_untracked() == Some(number) {
                state.sort_hint.set(None);
            }
        },
        Duration::from_secs(HINT_SECONDS),
    );
}

/// The Sort button, which names the active sort, and beside it the way back to Manual order.
#[component]
pub(super) fn SortControl() -> impl IntoView {
    let state = expect_context::<State>();
    let node = NodeRef::<html::Button>::new();
    let on = Memo::new(move |_| state.sort.get() != Sort::Manual);
    view! {
        <span class="sort-control">
            <button
                node_ref=node
                type="button"
                class="button"
                class:primary=move || on.get()
                aria-haspopup="menu"
                aria-expanded=move || state.menu.with(|menu| {
                    menu.as_ref().is_some_and(|open| open.kind == MenuKind::Sort)
                }).to_string()
                data-sort-options=""
                on:click=move |event| sidebar::toggle_menu(state, MenuKind::Sort, &event)
            >
                {move || match state.sort.get() {
                    Sort::Manual => "Sort".to_string(),
                    sort => format!("Sort: {}", sort.title()),
                }}
            </button>
            {move || on.get().then(|| view! {
                <button
                    type="button"
                    class="button sort-clear"
                    aria-label="Back to manual order"
                    title="Back to manual order"
                    on:click=move |_| {
                        // This button goes away, so focus moves first.
                        if let Some(button) = node.get_untracked() {
                            let _ = button.focus();
                        }
                        state.sort.set(Sort::Manual);
                    }
                >"×"</button>
            })}
        </span>
    }
}

/// Says why a drag within a lane did nothing. It gives way to the message toast, in the same place.
#[component]
pub(super) fn SortHint() -> impl IntoView {
    let state = expect_context::<State>();
    Effect::new(move |_| {
        if state.shown_sort() == Sort::Manual && state.sort_hint.get_untracked().is_some() {
            state.sort_hint.set(None);
        }
    });
    move || {
        let showing = state.sort_hint.with(Option::is_some) && state.message.with(Option::is_none);
        let sort = state.shown_sort();
        (showing && sort != Sort::Manual).then(|| view! {
            <div class="toast sort-hint" role="status">
                <span>{format!("Manual order is off. Cards are sorted by {}.", sort.title().to_lowercase())}</span>
                <span class="sort-hint-actions">
                    <button type="button" class="button" on:click=move |_| state.sort.set(Sort::Manual)>
                        "Use manual order"
                    </button>
                    <button type="button" class="icon" aria-label="Dismiss" on:click=move |_| state.sort_hint.set(None)>"×"</button>
                </span>
            </div>
        })
    }
}
