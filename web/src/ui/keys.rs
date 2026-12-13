//! ⌨️ What each shortcut does, and the "?" dialog that lists them.

use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::{Dialog, Page, State, Tab, board_menus, search};
use crate::commands::{self, Step};
use crate::shortcuts::{GROUPS, LIST, Shortcut};

/// Runs a shortcut the way its button, menu item or command does.
pub(super) fn dispatch(state: State, shortcut: Shortcut) {
    match shortcut {
        Shortcut::NewWorkItem => state.open_new_work_item(),
        Shortcut::Search => state.open_search(),
        Shortcut::AllProjects => state.open_all_projects(),
        Shortcut::GoHome => state.open_page(Page::Home),
        Shortcut::GoMyWork => state.open_page(Page::MyWork),
        Shortcut::GoTeam => state.open_page(Page::Team),
        Shortcut::GoArchived => state.open_tab(Tab::Archived),
        Shortcut::OpenTab(tab) => state.open_tab(tab),
        Shortcut::NextLane => step_lane(state, Step::Next),
        Shortcut::PreviousLane => step_lane(state, Step::Previous),
        Shortcut::MarkDone => {
            if let Some(item) = search::open_item(state)
                && let Some(lane_id) = commands::done_lane(&item)
            {
                board_menus::move_to_lane(state, &item.task_id, &lane_id);
            }
        }
        Shortcut::Rename => rename(state),
        Shortcut::ToggleSidebar => state.set_sidebar_hidden(!state.sidebar_hidden.get_untracked()),
        Shortcut::ShowShortcuts => show_shortcuts(state),
    }
}

pub(super) fn show_shortcuts(state: State) {
    state.menu.set(None);
    state.dialog.set(Some(Dialog::Shortcuts));
}

/// Moves the open item a lane along; nothing at the ends or before its lanes are loaded.
fn step_lane(state: State, step: Step) {
    if let Some(item) = search::open_item(state)
        && let Some(lane_id) = commands::next_lane(&item, step)
    {
        board_menus::move_to_lane(state, &item.task_id, &lane_id);
    }
}

fn find<T: JsCast>(selector: &str) -> Option<T> {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector(selector).ok().flatten())
        .and_then(|element| element.dyn_into::<T>().ok())
}

/// Puts focus in the panel's Title with its text selected, leaving History first.
pub(super) fn rename(state: State) {
    state.rename_asked.update(|asked| *asked += 1);
    // The Details tab, and with it the field, is drawn after this.
    request_animation_frame(|| {
        if let Some(input) = find::<web_sys::HtmlInputElement>(".panel .title-field") {
            let _ = input.focus();
            input.select();
        }
    });
}

/// Every shortcut, by group.
#[component]
pub fn ShortcutsDialog() -> impl IntoView {
    let state = expect_context::<State>();
    // The box takes focus: focusing Close, at the end, would scroll a tall list past its top.
    let dialog = NodeRef::<html::Div>::new();
    Effect::new(move |_| {
        if let Some(dialog) = dialog.get() {
            let _ = dialog.focus();
        }
    });
    let groups = GROUPS.map(|group| {
        let rows = LIST.iter().filter(|listed| listed.group == group).map(|listed| {
            view! {
                <li class="shortcut-row">
                    <span>{listed.what}</span>
                    <span class="shortcut-keys">
                        {listed.keys.iter().map(|key| view! { <kbd>{*key}</kbd> }).collect_view()}
                    </span>
                </li>
            }
        });
        view! {
            <h3>{group}</h3>
            <ul class="shortcut-list">{rows.collect_view()}</ul>
        }
    });
    view! {
        <div class="overlay tall" on:click=move |_| state.dialog.set(None)>
            <div
                class="dialog shortcuts-dialog"
                node_ref=dialog
                tabindex="-1"
                role="dialog"
                aria-modal="true"
                aria-label="Keyboard Shortcuts"
                on:click=|event| event.stop_propagation()
            >
                <h2>"Keyboard Shortcuts"</h2>
                {groups.into_iter().collect_view()}
                <div class="dialog-actions">
                    <button type="button" class="button" on:click=move |_| state.dialog.set(None)>"Close"</button>
                </div>
            </div>
        </div>
    }
}
