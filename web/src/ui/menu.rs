//! 📑 The one popup menu: keyboard, outside clicks, and placement. Whoever shows it says where
//! focus goes when it closes.

use leptos::ev;
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::board::StatusIcon;
use crate::menu::{Anchor, Step, origin, origin_css, place, step};
use crate::model::Status;

const ITEMS: &str = "[role^='menuitem']";

#[derive(Clone)]
pub enum Entry {
    Action {
        label: String,
        enabled: bool,
        destructive: bool,
        run: Callback<()>,
    },
    Radio {
        label: String,
        checked: bool,
        /// Drawn before the label; not part of the item's name.
        icon: Option<Status>,
        run: Callback<()>,
    },
    Check {
        label: String,
        checked: bool,
        run: Callback<()>,
    },
    /// A muted group title.
    Heading(String),
    /// Muted explanatory text.
    Note(String),
    Separator,
    /// Entries that open inline below their item.
    Submenu {
        label: String,
        entries: Vec<Entry>,
    },
}

/// The open submenu and the focused item. A host that provides this keeps both when it redraws the
/// menu with newer data.
#[derive(Clone, Copy)]
pub struct MenuMemory {
    expanded: RwSignal<Option<String>>,
    focused: StoredValue<Option<String>>,
}

impl MenuMemory {
    pub fn new() -> Self {
        Self { expanded: RwSignal::new(None), focused: StoredValue::new(None) }
    }

    pub fn reset(&self) {
        self.expanded.set(None);
        self.focused.set_value(None);
    }
}

#[derive(Clone, Copy)]
struct Context {
    node: NodeRef<html::Div>,
    memory: MenuMemory,
    on_close: Callback<bool>,
}

fn items(menu: &web_sys::Element) -> Vec<web_sys::HtmlElement> {
    let Ok(found) = menu.query_selector_all(ITEMS) else { return Vec::new() };
    (0..found.length())
        .filter_map(|index| found.item(index))
        .filter_map(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        .collect()
}

fn active_element() -> Option<web_sys::Element> {
    web_sys::window()?.document()?.active_element()
}

fn focus_step(menu: &web_sys::Element, direction: Step) {
    let items = items(menu);
    let enabled: Vec<bool> =
        items.iter().map(|item| item.get_attribute("aria-disabled").as_deref() != Some("true")).collect();
    let current = active_element().and_then(|active| items.iter().position(|item| item.is_same_node(Some(&active))));
    if let Some(index) = step(&enabled, current, direction) {
        let _ = items[index].focus();
    }
}

/// Focuses the first element in the menu whose `attribute` is `value`.
fn focus_marked(menu: &web_sys::Element, attribute: &str, value: &str) -> bool {
    items(menu)
        .into_iter()
        .find(|item| item.get_attribute(attribute).as_deref() == Some(value))
        .is_some_and(|item| item.focus().is_ok())
}

fn expand(context: Context, submenu: String) {
    context.memory.expanded.set(Some(submenu.clone()));
    // The children are in the page by the next frame.
    request_animation_frame(move || {
        let Some(menu) = context.node.try_get_untracked().flatten() else { return };
        let first = format!("[data-group=\"{submenu}\"] {ITEMS}");
        if let Ok(Some(first)) = menu.query_selector(&first)
            && let Ok(first) = first.dyn_into::<web_sys::HtmlElement>()
        {
            let _ = first.focus();
        }
    });
}

/// One row of the menu that does something when chosen.
struct Item {
    role: &'static str,
    label: String,
    checked: Option<bool>,
    icon: Option<Status>,
    enabled: bool,
    destructive: bool,
    run: Callback<()>,
}

fn item(context: Context, item: Item) -> AnyView {
    let Item { role, label, checked, icon, enabled, destructive, run } = item;
    // `view!` builds the child before the attributes, so they need their own copies.
    let (key, title, data_key) = (label.clone(), label.clone(), label.clone());
    view! {
        <button
            type="button"
            class="menu-item"
            class:destructive=destructive
            role=role
            tabindex="-1"
            title=title
            data-key=data_key
            aria-checked=checked.map(|checked| checked.to_string())
            aria-disabled=(!enabled).then_some("true")
            on:focus=move |_| context.memory.focused.set_value(Some(key.clone()))
            on:click=move |_| {
                if enabled {
                    context.on_close.run(true);
                    run.run(());
                }
            }
        >{icon.map(|status| view! { <StatusIcon status=status /> })}<span class="menu-label">{label}</span></button>
    }
    .into_any()
}

fn entry_view(context: Context, entry: Entry) -> AnyView {
    match entry {
        Entry::Action { label, enabled, destructive, run } => {
            item(context, Item { role: "menuitem", label, checked: None, icon: None, enabled, destructive, run })
        }
        Entry::Radio { label, checked, icon, run } => {
            let (role, checked) = ("menuitemradio", Some(checked));
            item(context, Item { role, label, checked, icon, enabled: true, destructive: false, run })
        }
        Entry::Check { label, checked, run } => {
            let (role, checked) = ("menuitemcheckbox", Some(checked));
            item(context, Item { role, label, checked, icon: None, enabled: true, destructive: false, run })
        }
        Entry::Heading(text) => view! { <div class="menu-heading" role="presentation">{text}</div> }.into_any(),
        Entry::Note(text) => view! { <div class="menu-note" role="presentation">{text}</div> }.into_any(),
        Entry::Separator => view! { <div class="menu-separator" role="separator"></div> }.into_any(),
        Entry::Submenu { label, entries } => {
            let expanded = context.memory.expanded;
            let submenu = label.clone();
            let is_open = Memo::new(move |_| expanded.with(|open| open.as_deref() == Some(submenu.as_str())));
            let (key, clicked, group) = (label.clone(), label.clone(), label.clone());
            view! {
                <button
                    type="button"
                    class="menu-item submenu-item"
                    role="menuitem"
                    tabindex="-1"
                    aria-expanded=move || is_open.get().to_string()
                    data-key=label.clone()
                    data-submenu=label.clone()
                    on:focus=move |_| context.memory.focused.set_value(Some(key.clone()))
                    on:click=move |_| {
                        if is_open.get_untracked() {
                            expanded.set(None);
                        } else {
                            expand(context, clicked.clone());
                        }
                    }
                ><span class="menu-label">{label.clone()}</span></button>
                {move || is_open.get().then(|| view! {
                    <div class="submenu" role="group" aria-label=group.clone() data-group=group.clone()>
                        {entries.clone().into_iter().map(|entry| entry_view(context, entry)).collect_view()}
                    </div>
                })}
            }
            .into_any()
        }
    }
}

#[component]
pub fn PopupMenu(
    /// aria-label of the role="menu" element, e.g. "Lane options for To Do", "Actions for OB-12".
    label: String,
    anchor: Anchor,
    entries: Vec<Entry>,
    /// Called when the menu should close; `true` means focus goes back to the opener.
    on_close: Callback<bool>,
) -> impl IntoView {
    let memory = use_context::<MenuMemory>().unwrap_or_else(MenuMemory::new);
    let node = NodeRef::<html::Div>::new();
    let context = Context { node, memory, on_close };
    let position = RwSignal::new(match anchor {
        Anchor::Point { x, y } => (x, y),
        Anchor::Below(button) => (button.left, button.top + button.height),
    });
    let popup_origin = RwSignal::new(String::new());
    let focused_once = StoredValue::new(false);

    // Places the menu once it has a size, and again when a submenu changes that size.
    Effect::new(move |_| {
        memory.expanded.track();
        if node.get().is_none() {
            return;
        }
        request_animation_frame(move || {
            let Some(menu) = node.try_get_untracked().flatten() else { return };
            let Some(window) = web_sys::window() else { return };
            let length = |value: Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue>| {
                value.ok().and_then(|value| value.as_f64()).unwrap_or_default()
            };
            let size = (f64::from(menu.offset_width()), f64::from(menu.offset_height()));
            let viewport = (length(window.inner_width()), length(window.inner_height()));
            let placed = place(anchor, size, viewport);
            position.try_set(placed);
            popup_origin.try_set(origin_css(origin(anchor, placed, size)));
            if focused_once.try_get_value() == Some(false) {
                focused_once.set_value(true);
                let remembered = memory.focused.get_value();
                if !remembered.is_some_and(|key| focus_marked(&menu, "data-key", &key)) {
                    focus_step(&menu, Step::First);
                }
            }
        });
    });

    let outside = window_event_listener(ev::pointerdown, move |event| {
        let target = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok());
        // The button that opened the menu closes it itself.
        let openers = ".menu, [data-lane-options][aria-expanded='true'], \
                       [data-project-options][aria-expanded='true'], .all-projects-button[aria-expanded='true'], \
                       [data-appearance-options][aria-expanded='true'], [data-filters-options][aria-expanded='true'], \
                       [data-display-options][aria-expanded='true'], [data-sort-options][aria-expanded='true']";
        let inside = target.is_some_and(|target| target.closest(openers).ok().flatten().is_some());
        if !inside {
            on_close.run(false);
        }
    });
    let resized = window_event_listener(ev::resize, move |_| on_close.run(false));
    on_cleanup(move || {
        outside.remove();
        resized.remove();
    });

    let keydown = move |event: web_sys::KeyboardEvent| {
        let Some(menu) = node.get_untracked() else { return };
        let key = event.key();
        // Alt+Shift+Arrow is the project switch, which the window handles.
        if event.alt_key() && event.shift_key() {
            return;
        }
        match key.as_str() {
            "ArrowDown" => focus_step(&menu, Step::Next),
            "ArrowUp" => focus_step(&menu, Step::Previous),
            "Home" => focus_step(&menu, Step::First),
            "End" => focus_step(&menu, Step::Last),
            "Escape" | "Tab" => on_close.run(true),
            "ArrowRight" => {
                if let Some(submenu) = active_element().and_then(|active| active.get_attribute("data-submenu")) {
                    expand(context, submenu);
                }
            }
            "ArrowLeft" => {
                let group = active_element()
                    .and_then(|active| active.closest("[data-group]").ok().flatten())
                    .and_then(|group| group.get_attribute("data-group"));
                if let Some(submenu) = group {
                    focus_marked(&menu, "data-submenu", &submenu);
                    memory.expanded.set(None);
                }
            }
            // The focused button activates itself.
            "Enter" | " " => {
                event.stop_propagation();
                return;
            }
            _ => return,
        }
        event.prevent_default();
        event.stop_propagation();
    };

    view! {
        <div
            node_ref=node
            class="menu"
            role="menu"
            aria-label=label
            tabindex="-1"
            style:left=move || format!("{}px", position.get().0)
            style:top=move || format!("{}px", position.get().1)
            style:--popup-origin=move || Some(popup_origin.get()).filter(|value| !value.is_empty())
            on:keydown=keydown
            on:contextmenu=|event| event.prevent_default()
        >
            {entries.into_iter().map(|entry| entry_view(context, entry)).collect_view()}
        </div>
    }
}
