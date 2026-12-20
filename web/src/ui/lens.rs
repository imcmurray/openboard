//! Browser glue for the lens (see `crate::lens`): refraction and colour dispersion on floating glass, in
//! Chromium only. Work happens only in observer callbacks, when an element appears, changes class or changes
//! size bucket. Any failure of a web API is ignored: that element keeps the stage-1 look.
//!
//! Observers ignore records that cannot change the tracked set, and no map is built while Solid is on.
//! The filter chain ports techniques from rust-glass (MIT OR Apache-2.0: MIT and Apache-2.0).

use std::cell::RefCell;
use std::rc::Rc;

use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{
    CanvasRenderingContext2d, Document, Element, HtmlCanvasElement, HtmlElement, ImageData, MutationObserver,
    MutationObserverInit, MutationRecord, Node, NodeList, ResizeObserver, ResizeObserverEntry,
};

use crate::lens::{self, Bucket, Slots};

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const ATTRIBUTE: &str = "data-lens";

/// Reads navigator.userAgentData.brands[*].brand. If one is Chromium, adds class "lens" to `<html>` and
/// returns true. Otherwise changes nothing and returns false.
pub fn enable_if_supported() -> bool {
    let Some(window) = web_sys::window() else { return false };
    let brands = brand_names(&window.navigator());
    let names: Vec<&str> = brands.iter().map(String::as_str).collect();
    if !lens::is_chromium(&names) {
        return false;
    }
    let Some(root) = window.document().and_then(|document| document.document_element()) else { return false };
    root.class_list().add_1("lens").is_ok()
}

fn brand_names(navigator: &web_sys::Navigator) -> Vec<String> {
    let get = |target: &JsValue, key: &str| js_sys::Reflect::get(target, &JsValue::from_str(key)).ok();
    let Some(data) = get(navigator, "userAgentData").filter(|data| data.is_object()) else { return Vec::new() };
    let Some(brands) = get(&data, "brands").filter(|brands| brands.is_object()) else { return Vec::new() };
    let Ok(brands) = brands.dyn_into::<js_sys::Array>() else { return Vec::new() };
    brands.iter().filter_map(|entry| get(&entry, "brand")?.as_string()).collect()
}

/// An element carrying (or about to carry) a `data-lens` attribute, and the bucket it was last sized to.
struct Tracked {
    element: HtmlElement,
    bucket: Option<Bucket>,
}

struct State {
    slots: Slots,
    tracked: Vec<Tracked>,
    canvas: Option<HtmlCanvasElement>,
}

type Shared = Rc<RefCell<State>>;

/// The hidden `<svg>` of lens filters, plus a one-time install of the observers.
#[component]
pub fn LensFilters() -> impl IntoView {
    Effect::new(move |installed: Option<bool>| {
        if installed == Some(true) {
            return true;
        }
        install()
    });
    view! {
        <svg
            class="lens-filters"
            aria-hidden="true"
            focusable="false"
            width="0"
            height="0"
            style="position:absolute;width:0;height:0;overflow:hidden;pointer-events:none"
        >
            <defs></defs>
        </svg>
    }
}

/// Starts the two observers and the first scan. False if the page is not ready (the effect reads no signal, so
/// it does not run again and the lens stays off).
fn install() -> bool {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else { return false };
    let Ok(Some(defs)) = document.query_selector("svg.lens-filters defs") else { return false };
    let Some(body) = document.body() else { return false };
    let state: Shared = Rc::new(RefCell::new(State { slots: Slots::new(), tracked: Vec::new(), canvas: None }));

    let on_resize = {
        let state = state.clone();
        let defs = defs.clone();
        Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
            for entry in entries.iter() {
                let Ok(entry) = entry.dyn_into::<ResizeObserverEntry>() else { continue };
                if let Ok(element) = entry.target().dyn_into::<HtmlElement>() {
                    size_element(&state, &defs, &element);
                }
            }
        })
    };
    let Ok(resize) = ResizeObserver::new(on_resize.as_ref().unchecked_ref()) else { return false };
    on_resize.forget();

    let root = document.document_element();
    let on_mutation = {
        let state = state.clone();
        let resize = resize.clone();
        let defs = defs.clone();
        let root = root.clone();
        Closure::<dyn FnMut(js_sys::Array, MutationObserver)>::new(move |records: js_sys::Array, _observer| {
            // Records about `<html>` itself (its class) only say whether Solid just turned off.
            let (about_root, others): (Vec<JsValue>, Vec<JsValue>) = records.iter().partition(|record| {
                let target = record.dyn_ref::<MutationRecord>().and_then(MutationRecord::target);
                target.is_some_and(|target| {
                    root.as_ref().is_some_and(|root| target.is_same_node(Some(root.unchecked_ref::<Node>())))
                })
            });
            if !about_root.is_empty() && !solid() {
                size_all(&state, &defs);
            }
            if others.is_empty() {
                return;
            }
            let tracked: Vec<HtmlElement> =
                state.borrow().tracked.iter().map(|tracked| tracked.element.clone()).collect();
            if worth_scanning(&others.into_iter().collect(), &tracked) {
                scan(&state, &resize);
            }
        })
    };
    let Ok(mutations) = MutationObserver::new(on_mutation.as_ref().unchecked_ref()) else { return false };
    on_mutation.forget();

    let options = js_sys::Object::new();
    let set = |key: &str, value: JsValue| {
        let _ = js_sys::Reflect::set(&options, &JsValue::from_str(key), &value);
    };
    set("childList", JsValue::TRUE);
    set("subtree", JsValue::TRUE);
    set("attributes", JsValue::TRUE);
    set("attributeFilter", js_sys::Array::of2(&"aria-current".into(), &"class".into()).into());
    let options: MutationObserverInit = options.unchecked_into();
    let _ = mutations.observe_with_options(&body, &options);

    // `<html>`'s class only, no subtree: tells when Solid turns on or off.
    if let Some(root) = &root {
        let gate = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&gate, &"attributes".into(), &JsValue::TRUE);
        let _ = js_sys::Reflect::set(&gate, &"attributeFilter".into(), &js_sys::Array::of1(&"class".into()).into());
        let _ = mutations.observe_with_options(root, &gate.unchecked_into::<MutationObserverInit>());
    }

    scan(&state, &resize);
    true
}

/// True while `<html>` has class "solid".
fn solid() -> bool {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.document_element())
        .is_some_and(|root| root.class_list().contains("solid"))
}

/// True if any record can add, remove or change the match of a lensed element. `tracked` are the elements
/// currently tracked. Never panics; any failed web call counts as "not relevant" for that record.
fn worth_scanning(records: &js_sys::Array, tracked: &[HtmlElement]) -> bool {
    let holds_tracked =
        |node: &Node| tracked.iter().any(|element| node.contains(Some(element.unchecked_ref::<Node>())));
    let adds_match = |node: Node| {
        node.dyn_into::<Element>().is_ok_and(|element| {
            element.matches(lens::SELECTOR).unwrap_or(false)
                || matches!(element.query_selector(lens::SELECTOR), Ok(Some(_)))
        })
    };
    let any_node = |list: NodeList, test: &dyn Fn(Node) -> bool| {
        (0..list.length()).any(|index| list.item(index).is_some_and(test))
    };
    records.iter().any(|record| {
        let Ok(record) = record.dyn_into::<MutationRecord>() else { return false };
        if record.type_() == "childList" {
            any_node(record.added_nodes(), &adds_match)
                || any_node(record.removed_nodes(), &|node| holds_tracked(&node))
        } else {
            record.target().is_some_and(|target| holds_tracked(&target) || adds_match(target))
        }
    })
}

/// Sizes every tracked, connected element again (used when Solid turns off).
fn size_all(state: &Shared, defs: &Element) {
    let elements: Vec<HtmlElement> = state
        .borrow()
        .tracked
        .iter()
        .filter(|tracked| tracked.element.is_connected())
        .map(|tracked| tracked.element.clone())
        .collect();
    for element in &elements {
        size_element(state, defs, element);
    }
}

/// Observes every matching element not yet tracked, and drops those that are gone or no longer match.
/// A scan that finds no change writes nothing to the DOM.
fn scan(state: &Shared, resize: &ResizeObserver) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else { return };
    let Ok(found) = document.query_selector_all(lens::SELECTOR) else { return };
    let state = &mut *state.borrow_mut();
    for index in 0..found.length() {
        let Some(element) = found.item(index).and_then(|node| node.dyn_into::<HtmlElement>().ok()) else { continue };
        if !state.tracked.iter().any(|tracked| tracked.element == element) {
            resize.observe(&element);
            state.tracked.push(Tracked { element, bucket: None });
        }
    }
    state.tracked.retain(|tracked| {
        let element = &tracked.element;
        let current = element.is_connected() && element.matches(lens::SELECTOR).unwrap_or(false);
        if !current {
            resize.unobserve(element);
            let _ = element.remove_attribute(ATTRIBUTE);
        }
        current
    });
}

/// The leading number of a computed `border-top-left-radius`, in px. Unparsable is 0.
fn leading_px(text: &str) -> f64 {
    let end = text.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(text.len());
    text[..end].parse().unwrap_or(0.0)
}

fn radius_of(element: &HtmlElement) -> f64 {
    let style = web_sys::window().and_then(|window| window.get_computed_style(element).ok().flatten());
    style
        .and_then(|style| style.get_property_value("border-top-left-radius").ok())
        .map_or(0.0, |text| leading_px(&text))
}

/// Gives the element a filter slot for its size bucket, building the slot's filter if the bucket is new.
fn size_element(state: &Shared, defs: &Element, element: &HtmlElement) {
    if solid() {
        return;
    }
    let (width, height) = (f64::from(element.offset_width()), f64::from(element.offset_height()));
    let bucket = lens::bucket_of(width, height, radius_of(element));
    let state = &mut *state.borrow_mut();
    let Some(index) = state.tracked.iter().position(|tracked| tracked.element == *element) else { return };
    let Some(bucket) = bucket else {
        let _ = element.remove_attribute(ATTRIBUTE);
        state.tracked[index].bucket = None;
        return;
    };
    if state.tracked[index].bucket == Some(bucket) && element.has_attribute(ATTRIBUTE) {
        return;
    }
    let in_use: Vec<Bucket> = state
        .tracked
        .iter()
        .enumerate()
        .filter(|(other, tracked)| *other != index && tracked.element.is_connected())
        .filter_map(|(_, tracked)| tracked.bucket)
        .collect();
    let acquired = state.slots.acquire(bucket, &in_use);
    if acquired.rebuild && write_filter(state, defs, acquired.slot, bucket).is_none() {
        // The slot would hold a stale filter: leave this element with the stage-1 look.
        let _ = element.remove_attribute(ATTRIBUTE);
        state.tracked[index].bucket = None;
        return;
    }
    if let Some(old) = acquired.evicted {
        for tracked in state.tracked.iter_mut().filter(|tracked| tracked.bucket == Some(old)) {
            let _ = tracked.element.remove_attribute(ATTRIBUTE);
            tracked.bucket = None;
        }
    }
    let _ = element.set_attribute(ATTRIBUTE, &acquired.slot.to_string());
    state.tracked[index].bucket = Some(bucket);
}

/// Encodes the map to a data: URL with one reused off-DOM canvas.
fn map_url(canvas: &mut Option<HtmlCanvasElement>, document: &Document, map: &lens::Map) -> Option<String> {
    if canvas.is_none() {
        *canvas = document.create_element("canvas").ok()?.dyn_into::<HtmlCanvasElement>().ok();
    }
    let canvas = canvas.as_ref()?;
    canvas.set_width(map.width);
    canvas.set_height(map.height);
    let context = canvas.get_context("2d").ok()??.dyn_into::<CanvasRenderingContext2d>().ok()?;
    let image =
        ImageData::new_with_u8_clamped_array_and_sh(Clamped(map.rgba.as_slice()), map.width, map.height).ok()?;
    context.put_image_data(&image, 0.0, 0.0).ok()?;
    canvas.to_data_url().ok()
}

fn svg(document: &Document, name: &str, attributes: &[(&str, &str)]) -> Option<Element> {
    let element = document.create_element_ns(Some(SVG_NS), name).ok()?;
    for (key, value) in attributes {
        element.set_attribute(key, value).ok()?;
    }
    Some(element)
}

fn children(parent: &Element) -> Vec<Element> {
    let mut found = Vec::new();
    let mut next = parent.first_element_child();
    while let Some(child) = next {
        next = child.next_element_sibling();
        found.push(child);
    }
    found
}

const KEEP_RED: &str = "1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0";
const KEEP_GREEN: &str = "0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0";
const KEEP_BLUE: &str = "0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0";

/// Writes slot `slot`'s filter for `bucket`: creates it the first time, then only updates its attributes.
fn write_filter(state: &mut State, defs: &Element, slot: usize, bucket: Bucket) -> Option<()> {
    let document = defs.owner_document()?;
    let lens = bucket.lens();
    let url = map_url(&mut state.canvas, &document, &lens::build_map(&lens))?;
    let scales = lens::scales(&lens);
    let id = lens::filter_id(slot);
    let (width, height) = (bucket.width.to_string(), bucket.height.to_string());

    let existing = children(defs).into_iter().find(|child| child.id() == id);
    let filter = match existing {
        Some(filter) => filter,
        None => {
            let filter = svg(
                &document,
                "filter",
                &[
                    ("id", id.as_str()),
                    ("filterUnits", "userSpaceOnUse"),
                    ("primitiveUnits", "userSpaceOnUse"),
                    ("color-interpolation-filters", "sRGB"),
                ],
            )?;
            let image = svg(
                &document,
                "feImage",
                &[("x", "0"), ("y", "0"), ("preserveAspectRatio", "none"), ("result", "map")],
            )?;
            filter.append_child(&image).ok()?;
            for (channel, keep, result) in [("r", KEEP_RED, "r"), ("g", KEEP_GREEN, "g"), ("b", KEEP_BLUE, "b")] {
                let pass = format!("d{channel}");
                let displace = svg(
                    &document,
                    "feDisplacementMap",
                    &[
                        ("in", "SourceGraphic"),
                        ("in2", "map"),
                        ("xChannelSelector", "R"),
                        ("yChannelSelector", "G"),
                        ("result", pass.as_str()),
                    ],
                )?;
                let attributes = [("in", pass.as_str()), ("type", "matrix"), ("values", keep), ("result", result)];
                let matrix = svg(&document, "feColorMatrix", &attributes)?;
                filter.append_child(&displace).ok()?;
                filter.append_child(&matrix).ok()?;
            }
            let first = svg(&document, "feBlend", &[("in", "r"), ("in2", "g"), ("mode", "screen"), ("result", "rg")])?;
            let second = svg(&document, "feBlend", &[("in", "rg"), ("in2", "b"), ("mode", "screen")])?;
            filter.append_child(&first).ok()?;
            filter.append_child(&second).ok()?;
            defs.append_child(&filter).ok()?;
            filter
        }
    };

    for (key, value) in [("x", "0"), ("y", "0"), ("width", width.as_str()), ("height", height.as_str())] {
        filter.set_attribute(key, value).ok()?;
    }
    let parts = children(&filter);
    let image = parts.first()?;
    image.set_attribute("href", &url).ok()?;
    image.set_attribute("width", &width).ok()?;
    image.set_attribute("height", &height).ok()?;
    for (index, scale) in [(1, scales.r), (3, scales.g), (5, scales.b)] {
        parts.get(index)?.set_attribute("scale", &scale.to_string()).ok()?;
    }
    Some(())
}
