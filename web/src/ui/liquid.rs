//! Browser glue for the liquid selection (see `crate::indicator`): one glass blob per group that slides to
//! the selected item on a spring, and a hover drop that fuses with it. Ported in spirit from rust-glass
//! (MIT or Apache-2.0).
//!
//! Work happens only in observer callbacks, pointer events and, while the blob moves, one animation frame at
//! a time (driven by `indicator::Driver`). Any failure of a web API is ignored: that group keeps the plain
//! highlight, because `data-liquid` is only ever set once everything is in place.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Element, Event, EventTarget, HtmlElement, MutationObserver, MutationRecord, Node, ResizeObserver};

use crate::indicator::{self, Conditions, Driver, GOO_FILTER_ID, Indicator, Motion, OFF_QUERIES};
use crate::menu::Rect;

/// The hidden SVG holding the goo filter: blur the layer, threshold its alpha so shapes that touch melt
/// together, then draw the crisp source over the result so each shape keeps its own edge. The glue writes
/// `stdDeviation` from `indicator::goo_blur`.
#[component]
pub fn LiquidFilters() -> impl IntoView {
    let markup = [
        r#"<defs><filter id=""#,
        GOO_FILTER_ID,
        r#"" x="-20%" y="-50%" width="140%" height="200%" color-interpolation-filters="sRGB">"#,
        r#"<feGaussianBlur in="SourceGraphic" stdDeviation="0" result="blur"/>"#,
        r#"<feColorMatrix in="blur" type="matrix" result="goo" "#,
        r#"values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 18 -7"/>"#,
        r#"<feComposite in="SourceGraphic" in2="goo" operator="atop"/>"#,
        "</filter></defs>",
    ]
    .concat();
    view! {
        <svg
            class="liquid-filters"
            aria-hidden="true"
            focusable="false"
            width="0"
            height="0"
            style="position:absolute;width:0;height:0;overflow:hidden;pointer-events:none"
            inner_html=markup
        ></svg>
    }
}

/// The glass indicator of one group, as the group's first child. `items` selects the group's items among the
/// container's direct children, `selected` marks the selected one.
#[component]
pub fn LiquidLayer(items: &'static str, selected: &'static str) -> impl IntoView {
    let layer = NodeRef::<html::Span>::new();
    let group = StoredValue::new_local(None::<Shared>);
    Effect::new(move |installed: Option<bool>| {
        if installed == Some(true) {
            return true;
        }
        let Some(layer) = layer.get() else { return false };
        if let Some(shared) = install(layer.unchecked_into::<HtmlElement>(), items, selected) {
            group.set_value(Some(shared));
        }
        true
    });
    on_cleanup(move || {
        if let Some(shared) = group.try_get_value().flatten() {
            teardown(&shared);
        }
    });
    view! {
        <span class="liquid" aria-hidden="true" node_ref=layer>
            <span class="liquid-blob" style="display:none"></span>
            <span class="liquid-drop" style="display:none"></span>
        </span>
    }
}

type Shared = Rc<RefCell<Group>>;

/// The blob rect (None = hidden), the drop rect (None = hidden) and the goo fuse of the last `write`.
#[derive(Clone, Copy, PartialEq)]
struct Written {
    blob: Option<Rect>,
    drop: Option<Rect>,
    fuse: f64,
}

struct Group {
    container: HtmlElement,
    layer: HtmlElement,
    blob: HtmlElement,
    drop_el: HtmlElement,
    items: &'static str,
    selected: &'static str,
    indicator: Indicator,
    driver: Driver,
    /// The selected element at the last refresh.
    current: Option<Element>,
    /// The item under the pointer.
    hovered: Option<Element>,
    /// Where the drop sits (layer-local), when it shows.
    drop_rect: Option<Rect>,
    /// What `write` last wrote, so an unchanged frame writes nothing. Empty after `close` and `teardown`.
    written: Option<Written>,
    /// The gate is open: `data-liquid` is set and the blob is drawn.
    on: bool,
    frame: Option<i32>,
    frame_fn: Option<js_sys::Function>,
    observed: Vec<Element>,
    resize: Option<ResizeObserver>,
    mutations: Vec<MutationObserver>,
    listeners: Vec<(EventTarget, &'static str, js_sys::Function)>,
    /// Closures that JavaScript still calls.
    keep: Vec<Box<dyn Any>>,
}

fn closure(f: impl FnMut(Event) + 'static) -> (Closure<dyn FnMut(Event)>, js_sys::Function) {
    let closure = Closure::<dyn FnMut(Event)>::new(f);
    let function = closure.as_ref().unchecked_ref::<js_sys::Function>().clone();
    (closure, function)
}

/// Watches `node` for the attributes in `filter` (and, with `tree`, for added and removed children below it).
fn observe_mutations(
    shared: &Shared,
    node: &Element,
    filter: &[&str],
    tree: bool,
    on_change: fn(&Shared, &js_sys::Array),
) -> Option<MutationObserver> {
    let weak: Weak<RefCell<Group>> = Rc::downgrade(shared);
    let callback = Closure::<dyn FnMut(js_sys::Array, MutationObserver)>::new(move |records, _observer| {
        if let Some(shared) = weak.upgrade() {
            on_change(&shared, &records);
        }
    });
    let observer = MutationObserver::new(callback.as_ref().unchecked_ref()).ok()?;
    let options = js_sys::Object::new();
    let set = |key: &str, value: JsValue| {
        let _ = js_sys::Reflect::set(&options, &JsValue::from_str(key), &value);
    };
    set("attributes", JsValue::TRUE);
    set("attributeFilter", filter.iter().map(|name| JsValue::from_str(name)).collect::<js_sys::Array>().into());
    if tree {
        set("childList", JsValue::TRUE);
        set("subtree", JsValue::TRUE);
    }
    let options: web_sys::MutationObserverInit = options.unchecked_into();
    observer.observe_with_options(node, &options).ok()?;
    shared.borrow_mut().keep.push(Box::new(callback));
    Some(observer)
}

/// Builds the group and its observers and listeners. None if a web API failed (the group stays plain).
fn install(layer: HtmlElement, items: &'static str, selected: &'static str) -> Option<Shared> {
    let container = layer.parent_element()?.dyn_into::<HtmlElement>().ok()?;
    let blob = layer.first_element_child()?.dyn_into::<HtmlElement>().ok()?;
    let drop_el = blob.next_element_sibling()?.dyn_into::<HtmlElement>().ok()?;
    let shared: Shared = Rc::new(RefCell::new(Group {
        container: container.clone(),
        layer,
        blob,
        drop_el,
        items,
        selected,
        indicator: Indicator::new(),
        driver: Driver::new(),
        current: None,
        hovered: None,
        drop_rect: None,
        written: None,
        on: false,
        frame: None,
        frame_fn: None,
        observed: Vec::new(),
        resize: None,
        mutations: Vec::new(),
        listeners: Vec::new(),
        keep: Vec::new(),
    }));
    if wire(&shared, &container).is_none() {
        teardown(&shared);
        return None;
    }
    apply_gate(&shared);
    Some(shared)
}

/// Creates the frame callback, the observers and the listeners.
fn wire(shared: &Shared, container: &HtmlElement) -> Option<()> {
    // The animation frame callback. It holds only a weak reference, so the group can go away.
    let weak = Rc::downgrade(shared);
    let frame = Closure::<dyn FnMut(f64)>::new(move |now: f64| {
        if let Some(shared) = weak.upgrade() {
            on_frame(&shared, now);
        }
    });
    shared.borrow_mut().frame_fn = Some(frame.as_ref().unchecked_ref::<js_sys::Function>().clone());
    shared.borrow_mut().keep.push(Box::new(frame));

    // Size and item changes.
    let weak = Rc::downgrade(shared);
    let on_resize = Closure::<dyn FnMut(js_sys::Array)>::new(move |_entries: js_sys::Array| {
        if let Some(shared) = weak.upgrade() {
            changed(&shared);
        }
    });
    let resize = ResizeObserver::new(on_resize.as_ref().unchecked_ref()).ok()?;
    resize.observe(container);
    {
        let mut group = shared.borrow_mut();
        group.keep.push(Box::new(on_resize));
        group.resize = Some(resize);
    }

    // The selection and the item set.
    let attributes = ["aria-current", "aria-selected", "class"];
    let selection = observe_mutations(shared, container, &attributes, true, on_selection)?;
    shared.borrow_mut().mutations.push(selection);
    // The gate: `solid` is a class of <html>.
    let root = web_sys::window()?.document()?.document_element()?;
    let gate = observe_mutations(shared, &root, &["class"], false, |shared, _| apply_gate(shared))?;
    shared.borrow_mut().mutations.push(gate);

    // The media queries behind the gate.
    let weak = Rc::downgrade(shared);
    let (gate_closure, gate_fn) = closure(move |_| {
        if let Some(shared) = weak.upgrade() {
            apply_gate(&shared);
        }
    });
    shared.borrow_mut().keep.push(Box::new(gate_closure));
    if let Some(window) = web_sys::window() {
        for query in OFF_QUERIES {
            let Ok(Some(list)) = window.match_media(query) else { continue };
            if list.add_event_listener_with_callback("change", &gate_fn).is_ok() {
                shared.borrow_mut().listeners.push((list.into(), "change", gate_fn.clone()));
            }
        }
    }

    // Hover, delegated on the container.
    for (name, over) in [("pointerover", true), ("pointerout", false)] {
        let weak = Rc::downgrade(shared);
        let (hover_closure, hover_fn) = closure(move |event| {
            if let Some(shared) = weak.upgrade() {
                on_hover(&shared, &event, over);
            }
        });
        if container.add_event_listener_with_callback(name, &hover_fn).is_ok() {
            let mut group = shared.borrow_mut();
            group.keep.push(Box::new(hover_closure));
            group.listeners.push((container.clone().into(), name, hover_fn));
        }
    }
    Some(())
}

/// Disconnects every observer, removes every listener, cancels the frame and leaves the plain highlight.
fn teardown(shared: &Shared) {
    let Ok(mut group) = shared.try_borrow_mut() else { return };
    let group = &mut *group;
    stop(group);
    group.on = false;
    group.written = None;
    if let Some(resize) = group.resize.take() {
        resize.disconnect();
    }
    for observer in group.mutations.drain(..) {
        observer.disconnect();
    }
    for (target, name, function) in group.listeners.drain(..) {
        let _ = target.remove_event_listener_with_callback(name, &function);
    }
    let _ = group.container.remove_attribute("data-liquid");
    let _ = group.layer.remove_attribute("data-goo");
    group.observed.clear();
    group.keep.clear();
}

// The gate

fn conditions() -> Conditions {
    let window = web_sys::window();
    let root = window.as_ref().and_then(|window| window.document()).and_then(|document| document.document_element());
    let matches = |index: usize| {
        let list = window.as_ref().and_then(|window| window.match_media(OFF_QUERIES[index]).ok().flatten());
        list.is_some_and(|list| list.matches())
    };
    Conditions {
        solid: root.is_none_or(|root| root.class_list().contains("solid")),
        reduced_motion: matches(0),
        reduced_transparency: matches(1),
        more_contrast: matches(2),
        forced_colors: matches(3),
    }
}

/// Opens or closes the gate when the conditions changed.
fn apply_gate(shared: &Shared) {
    let Ok(mut group) = shared.try_borrow_mut() else { return };
    let group = &mut *group;
    let enabled = indicator::enabled(conditions());
    if enabled == group.on {
        return;
    }
    if enabled {
        group.on = true;
        if group.container.set_attribute("data-liquid", "on").is_err() {
            group.on = false;
            return;
        }
        refresh(group, true);
    } else {
        close(group);
    }
}

fn close(group: &mut Group) {
    group.on = false;
    let _ = group.container.remove_attribute("data-liquid");
    stop(group);
    group.indicator = Indicator::new();
    group.current = None;
    group.hovered = None;
    group.drop_rect = None;
    group.written = None;
    hide(&group.blob);
    hide(&group.drop_el);
    let _ = group.layer.remove_attribute("data-goo");
    if let Some(resize) = &group.resize {
        for item in group.observed.drain(..) {
            resize.unobserve(&item);
        }
    }
}

// Measuring

fn items_of(group: &Group) -> Vec<Element> {
    let Ok(list) = group.container.query_selector_all(&format!(":scope > {}", group.items)) else { return Vec::new() };
    (0..list.length()).filter_map(|index| list.item(index)?.dyn_into::<Element>().ok()).collect()
}

fn selected_of(group: &Group) -> Option<Element> {
    group.container.query_selector(&format!(":scope > {}{}", group.items, group.selected)).ok().flatten()
}

/// `element`'s rect in the container's padding box, scroll offset included.
fn local_rect(container: &HtmlElement, element: &Element) -> Rect {
    let outer = container.get_bounding_client_rect();
    let inner = element.get_bounding_client_rect();
    Rect {
        left: inner.left() - outer.left() + f64::from(container.scroll_left()) - f64::from(container.client_left()),
        top: inner.top() - outer.top() + f64::from(container.scroll_top()) - f64::from(container.client_top()),
        width: inner.width(),
        height: inner.height(),
    }
}

/// The layer covers the whole scrollable area, so the goo filter does not cut the blob off when it scrolls.
fn size_layer(group: &Group) {
    let (container, style) = (&group.container, group.layer.style());
    for (name, scroll, client) in [
        ("width", container.scroll_width(), container.client_width()),
        ("height", container.scroll_height(), container.client_height()),
    ] {
        let current = style.get_property_value(name).unwrap_or_default();
        if scroll > client {
            let wanted = format!("{scroll}px");
            if current != wanted {
                let _ = style.set_property(name, &wanted);
            }
        } else if !current.is_empty() {
            let _ = style.remove_property(name);
        }
    }
}

fn copy_radius(from: &Element, to: &HtmlElement) {
    let radius = web_sys::window()
        .and_then(|window| window.get_computed_style(from).ok().flatten())
        .and_then(|style| style.get_property_value("border-top-left-radius").ok())
        .filter(|radius| !radius.is_empty());
    if let Some(radius) = radius {
        let _ = to.style().set_property("border-radius", &radius);
    }
}

/// Measures the group and acts on what changed. `force` places the blob at the selection at once.
fn refresh(group: &mut Group, force: bool) {
    if !group.on {
        return;
    }
    let items = items_of(group);
    if let Some(resize) = &group.resize {
        group.observed.retain(|old| {
            let kept = items.contains(old);
            if !kept {
                resize.unobserve(old);
            }
            kept
        });
        for item in &items {
            if !group.observed.contains(item) {
                resize.observe(item);
                group.observed.push(item.clone());
            }
        }
    }
    size_layer(group);
    let selected = selected_of(group);
    let index = selected.as_ref().and_then(|selected| items.iter().position(|item| item == selected));
    let rects: Vec<Rect> = items.iter().map(|item| local_rect(&group.container, item)).collect();
    let Some(target) = indicator::target(&rects, index) else {
        // No selection: nothing shows, and the next selection appears in place.
        group.current = None;
        group.indicator.set_target(None);
        stop(group);
        refresh_hover(group);
        write(group);
        return;
    };
    let same = group.current == selected && group.current.is_some();
    if !same && let Some(selected) = &selected {
        copy_radius(selected, &group.blob);
    }
    group.current = selected;
    if force || same {
        // The same element at another place (or the first placement): jump there.
        if force || group.indicator.target() != Some(target) {
            group.indicator.set_target(Some(target));
            group.indicator.snap();
            stop(group);
        }
    } else {
        group.indicator.set_target(Some(target));
        if group.driver.wake(&group.indicator) {
            request(group);
        }
    }
    refresh_hover(group);
    write(group);
}

fn refresh_hover(group: &mut Group) {
    let hovered = group.hovered.clone().filter(|hovered| hovered.is_connected());
    group.drop_rect = match &hovered {
        Some(hovered) if Some(hovered) != group.current.as_ref() && group.current.is_some() => {
            copy_radius(hovered, &group.drop_el);
            Some(local_rect(&group.container, hovered))
        }
        _ => None,
    };
    group.hovered = hovered;
}

/// True if any record is a childList change whose target is the container, or an attribute change on a
/// direct child of the container other than the liquid layer.
fn worth_refreshing(records: &js_sys::Array, container: &HtmlElement, layer: &HtmlElement) -> bool {
    let container: &Node = container.unchecked_ref();
    let layer: &Node = layer.unchecked_ref();
    records.iter().any(|record| {
        let Ok(record) = record.dyn_into::<MutationRecord>() else { return false };
        let Some(target) = record.target() else { return false };
        if record.type_() == "childList" {
            target.is_same_node(Some(container))
        } else {
            !target.is_same_node(Some(layer))
                && target.parent_node().is_some_and(|parent| parent.is_same_node(Some(container)))
        }
    })
}

/// The selection observer: refreshes only for records that can change the items or the selection.
fn on_selection(shared: &Shared, records: &js_sys::Array) {
    let (container, layer) = match shared.try_borrow() {
        Ok(group) => (group.container.clone(), group.layer.clone()),
        Err(_) => return,
    };
    if worth_refreshing(records, &container, &layer) {
        changed(shared);
    }
}

fn changed(shared: &Shared) {
    let Ok(mut group) = shared.try_borrow_mut() else { return };
    refresh(&mut group, false);
}

// Drawing

fn hide(element: &HtmlElement) {
    let _ = element.style().set_property("display", "none");
}

fn place(element: &HtmlElement, rect: Rect) {
    let style = element.style();
    let _ = style.remove_property("display");
    for (name, value) in [("left", rect.left), ("top", rect.top), ("width", rect.width), ("height", rect.height)] {
        let _ = style.set_property(name, &format!("{value}px"));
    }
}

/// Writes the blob, the drop and the goo for the current state. The only DOM writes of a frame.
fn write(group: &mut Group) {
    let shown = group.indicator.shown();
    let (drop, fuse) = match (shown, group.drop_rect) {
        (Some(blob), Some(drop_rect)) => (Some(drop_rect), indicator::fuse(indicator::gap(&blob, &drop_rect))),
        _ => (None, 0.0),
    };
    let before = group.written;
    // Only what differs from the last write touches the DOM.
    if before.is_none_or(|before| before.blob != shown) {
        match shown {
            Some(rect) => place(&group.blob, rect),
            None => hide(&group.blob),
        }
    }
    if before.is_none_or(|before| before.drop != drop) {
        match drop {
            Some(rect) => place(&group.drop_el, rect),
            None => hide(&group.drop_el),
        }
    }
    if before.is_none_or(|before| before.fuse != fuse) {
        goo(group, fuse);
    }
    group.written = Some(Written { blob: shown, drop, fuse });
}

/// Sets the shared filter's blur and the layer's `data-goo` for a fuse amount.
fn goo(group: &Group, fuse: f64) {
    if fuse > 0.0 {
        let blur = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id(GOO_FILTER_ID))
            .and_then(|filter| filter.first_element_child());
        if let Some(blur) = blur {
            let _ = blur.set_attribute("stdDeviation", &format!("{:.2}", indicator::goo_blur(fuse)));
        }
        let _ = group.layer.set_attribute("data-goo", "");
    } else {
        let _ = group.layer.remove_attribute("data-goo");
    }
}

// Frames

fn request(group: &mut Group) {
    let requested = match (web_sys::window(), &group.frame_fn) {
        (Some(window), Some(function)) => window.request_animation_frame(function).ok(),
        _ => None,
    };
    if let Some(id) = requested {
        group.frame = Some(id);
        let _ = group.layer.set_attribute("data-liquid-moving", "");
    } else {
        // No frames: arrive at once.
        group.indicator.snap();
        group.driver.stop();
    }
}

/// Nothing pending: the driver is stopped, any requested frame cancelled.
fn stop(group: &mut Group) {
    group.driver.stop();
    if let Some(id) = group.frame.take()
        && let Some(window) = web_sys::window()
    {
        let _ = window.cancel_animation_frame(id);
    }
    let _ = group.layer.remove_attribute("data-liquid-moving");
}

fn on_frame(shared: &Shared, now: f64) {
    let Ok(mut group) = shared.try_borrow_mut() else { return };
    let group = &mut *group;
    group.frame = None;
    if !group.on {
        stop(group);
        return;
    }
    let more = group.driver.frame(&mut group.indicator, now, Motion::Spring);
    if more {
        request(group);
    } else {
        let _ = group.layer.remove_attribute("data-liquid-moving");
    }
    write(group);
}

// Hover

fn on_hover(shared: &Shared, event: &Event, over: bool) {
    let Ok(mut group) = shared.try_borrow_mut() else { return };
    let group = &mut *group;
    if !group.on {
        return;
    }
    let get = |key: &str| js_sys::Reflect::get(event, &JsValue::from_str(key)).ok();
    if get("pointerType").and_then(|kind| kind.as_string()).as_deref() == Some("touch") {
        return;
    }
    if over {
        let target = event.target().and_then(|target| target.dyn_into::<Element>().ok());
        let found = target.and_then(|target| target.closest(group.items).ok().flatten());
        let container: &Element = group.container.unchecked_ref();
        let item = found.filter(|item| item.parent_element().as_ref() == Some(container));
        if item.is_none() && group.hovered.is_none() {
            return;
        }
        group.hovered = item;
    } else {
        // Moving to another item is handled by the `pointerover` that follows.
        let inside = get("relatedTarget")
            .and_then(|related| related.dyn_into::<web_sys::Node>().ok())
            .is_some_and(|related| group.container.contains(Some(&related)));
        if inside {
            return;
        }
        group.hovered = None;
    }
    refresh_hover(group);
    write(group);
}
