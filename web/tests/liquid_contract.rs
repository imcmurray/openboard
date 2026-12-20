//! Contracts of the liquid selection that can be read from the sources, the stylesheet and the docs.
//! Run with `cargo test --test liquid_contract`.

use openboard_web::indicator::{GOO_FILTER_ID, OFF_QUERIES};

const CSS: &str = include_str!("../style.css");
const INDICATOR: &str = include_str!("../src/indicator.rs");
const UI_LIQUID: &str = include_str!("../src/ui/liquid.rs");
const UI_MOD: &str = include_str!("../src/ui/mod.rs");
const UI_SIDEBAR: &str = include_str!("../src/ui/sidebar.rs");
const DOCS: &str = include_str!("../../docs/web/08-look-and-themes.md");

const GATE: &str = "html:not(.solid) ";

/// Every block of the stylesheet: its path (`outer >> inner`) and what it declares itself.
fn rules(css: &str) -> Vec<(String, String)> {
    let mut plain = String::new();
    let mut rest = css;
    while let Some((before, comment)) = rest.split_once("/*") {
        plain.push_str(before);
        rest = comment.split_once("*/").map_or("", |(_, after)| after);
    }
    plain.push_str(rest);

    let mut open: Vec<(String, String)> = Vec::new();
    let mut done = Vec::new();
    let mut text = String::new();
    for character in plain.chars() {
        match character {
            '{' => {
                let selector = text.rsplit(';').next().unwrap_or_default().trim().to_string();
                open.push((selector, String::new()));
                text.clear();
            }
            '}' => {
                let (selector, mut body) = open.pop().expect("balanced braces");
                body.push_str(&text);
                text.clear();
                let mut path: Vec<&str> = open.iter().map(|(outer, _)| outer.as_str()).collect();
                path.push(&selector);
                done.push((path.join(" >> "), body));
            }
            _ => text.push(character),
        }
    }
    done
}

fn value(body: &str, name: &str) -> Option<String> {
    body.split(';').find_map(|declaration| {
        let (found, value) = declaration.split_once(':')?;
        (found.trim() == name).then(|| value.trim().to_string())
    })
}

fn declared_names(body: &str) -> Vec<String> {
    body.split(';')
        .filter_map(|declaration| declaration.split_once(':'))
        .map(|(name, _)| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect()
}

fn liquid_rules() -> Vec<(usize, String, String)> {
    rules(CSS)
        .into_iter()
        .enumerate()
        .filter(|(_, (path, _))| path.contains("liquid"))
        .map(|(index, (path, body))| (index, path, body))
        .collect()
}

fn last_segment(path: &str) -> &str {
    path.rsplit(" >> ").next().unwrap_or_default()
}

fn comma_parts(selector: &str) -> Vec<&str> {
    selector.split(',').map(str::trim).collect()
}

/// The last compound of one selector.
fn last_compound(part: &str) -> &str {
    part.rsplit([' ', '>']).next().unwrap_or_default()
}

fn count(source: &str, needle: &str) -> usize {
    source.matches(needle).count()
}

#[test]
fn should_find_the_liquid_rules() {
    assert!(liquid_rules().len() >= 8, "only {} liquid rules", liquid_rules().len());
}

// Criterion 17
#[test]
fn indicator_rs_names_rust_glass_and_stays_pure() {
    for needle in ["rust-glass", "MIT", "Apache-2.0"] {
        assert!(INDICATOR.contains(needle), "indicator.rs lacks `{needle}`");
    }
    for needle in ["web_sys", "js_sys", "leptos"] {
        assert!(!INDICATOR.contains(needle), "indicator.rs mentions `{needle}`");
    }
}

// Criterion 18
#[test]
fn every_liquid_rule_is_gated_except_the_bare_display_none() {
    let mut bare = 0;
    for (_, path, body) in liquid_rules() {
        if path == ".liquid" {
            bare += 1;
            assert_eq!(declared_names(&body), ["display"], "`.liquid` declares {body}");
            assert_eq!(value(&body, "display").as_deref(), Some("none"));
        } else {
            assert!(last_segment(&path).starts_with(GATE), "`{path}` is not gated");
        }
    }
    assert_eq!(bare, 1, "exactly one bare .liquid rule");
}

// Criterion 19
#[test]
fn the_goo_filter_sits_on_the_layer_only_and_needs_data_goo() {
    assert_eq!(GOO_FILTER_ID, "liquid-goo");
    let wanted = format!("url(#{GOO_FILTER_ID})");
    let mut found = 0;
    for (path, body) in rules(CSS) {
        let Some(filter) = value(&body, "filter") else { continue };
        if !filter.contains(GOO_FILTER_ID) {
            continue;
        }
        for part in comma_parts(last_segment(&path)) {
            let subject = last_compound(part);
            assert!(
                subject.starts_with(".liquid") && !subject.starts_with(".liquid-"),
                "`{part}` puts the goo filter on `{subject}`"
            );
            assert!(subject.contains("[data-goo]"), "`{part}` does not require [data-goo]");
        }
        assert_eq!(filter, wanted);
        found += 1;
    }
    assert!(found >= 1, "no rule declares the goo filter");
    for (_, path, body) in liquid_rules() {
        if path.contains(" >> ") {
            continue;
        }
        if comma_parts(&path).iter().any(|part| last_compound(part).starts_with(".liquid"))
            && let Some(filter) = value(&body, "filter")
        {
            assert!(filter == wanted || filter == "none", "`{path}` filter `{filter}`");
            if filter == wanted {
                assert!(path.contains("[data-goo]"), "`{path}`");
            }
        }
    }
    assert!(CSS.contains(&wanted));
    assert!(UI_LIQUID.contains("liquid-goo") || UI_LIQUID.contains("GOO_FILTER_ID"));
}

// Criterion 20
#[test]
fn each_off_query_hides_the_layer_after_the_rule_that_shows_it() {
    let all = rules(CSS);
    let shown_at = all
        .iter()
        .position(|(path, body)| {
            path.starts_with(GATE)
                && !path.contains(" >> ")
                && comma_parts(path).iter().any(|part| last_compound(part) == ".liquid")
                && value(body, "display").is_some_and(|display| display != "none")
        })
        .expect("a gated rule that displays .liquid");
    assert_eq!(OFF_QUERIES.len(), 4);
    for query in OFF_QUERIES {
        let prefix = format!("@media {query} >> {GATE}");
        let found = all.iter().enumerate().any(|(index, (path, body))| {
            path.starts_with(&prefix)
                && path.contains(".liquid")
                && value(body, "display").as_deref() == Some("none")
                && index > shown_at
        });
        assert!(found, "no reset for `{query}` after the rule that shows the layer");
    }
}

// Criterion 21
#[test]
fn item_rules_in_liquid_mode_declare_only_custom_properties() {
    let mut checked = 0;
    for (_, path, body) in liquid_rules() {
        if !path.contains("[data-liquid") || path.contains(" >> ") {
            continue;
        }
        for part in comma_parts(&path) {
            let subject = last_compound(part);
            if subject.starts_with(".liquid") || subject.contains("data-liquid") {
                continue;
            }
            checked += 1;
            let names = declared_names(&body);
            assert!(!names.is_empty(), "`{path}` declares nothing");
            for name in names {
                assert!(name.starts_with("--"), "item rule `{part}` declares `{name}`");
            }
        }
    }
    assert!(checked >= 2, "only {checked} item selectors found");
}

// Criterion 22
#[test]
fn liquid_rules_use_no_backdrop_motion_or_lens() {
    for (_, path, body) in liquid_rules() {
        for name in ["backdrop-filter", "-webkit-backdrop-filter", "animation", "transition", "transform"] {
            assert!(value(&body, name).is_none(), "`{path}` declares {name}");
        }
        assert!(!body.contains("backdrop-filter"), "`{path}`");
        assert!(!path.contains("data-lens") && !body.contains("data-lens"), "`{path}` mentions data-lens");
        assert!(!path.contains("--lens") && !body.contains("--lens"), "`{path}` mentions --lens");
    }
}

// Layer is painted under the items and takes no events (Behaviour 16, 19).
#[test]
fn the_layer_paints_under_the_items_and_takes_no_pointer() {
    let layer = liquid_rules()
        .into_iter()
        .find(|(_, path, body)| {
            !path.contains(" >> ") && value(body, "display").as_deref() == Some("block") && path.contains(".liquid")
        })
        .expect("the layer rule");
    assert_eq!(value(&layer.2, "pointer-events").as_deref(), Some("none"));
    assert_eq!(value(&layer.2, "z-index").as_deref(), Some("-1"));
    assert_eq!(value(&layer.2, "position").as_deref(), Some("absolute"));
    let container = liquid_rules()
        .into_iter()
        .find(|(_, path, body)| !path.contains(" >> ") && value(body, "isolation").is_some())
        .expect("the container rule");
    assert_eq!(value(&container.2, "isolation").as_deref(), Some("isolate"));
    assert_eq!(value(&container.2, "position").as_deref(), Some("relative"));
}

// Criterion 23
#[test]
fn the_space_bar_centres_its_spaces_not_the_layer() {
    let all = rules(CSS);
    for (path, _) in &all {
        assert!(
            path != ".space-bar nav > :first-child" && path != ".space-bar nav > :last-child",
            "`{path}` still centres the first/last child"
        );
    }
    let first = all.iter().find(|(path, _)| path == ".space-bar nav > .space:first-of-type").expect("first-of-type");
    assert_eq!(value(&first.1, "margin-left").as_deref(), Some("auto"));
    let last = all.iter().find(|(path, _)| path == ".space-bar nav > .space:last-of-type").expect("last-of-type");
    assert_eq!(value(&last.1, "margin-right").as_deref(), Some("auto"));
}

// Criterion 24
#[test]
fn the_glue_owns_the_frames_and_uses_no_timers() {
    for needle in [
        "request_animation_frame",
        "cancel_animation_frame",
        "Driver",
        "feGaussianBlur",
        "feColorMatrix",
        "ResizeObserver",
        "MutationObserver",
        "OFF_QUERIES",
    ] {
        assert!(UI_LIQUID.contains(needle), "ui/liquid.rs lacks `{needle}`");
    }
    assert!(UI_LIQUID.contains("matchMedia") || UI_LIQUID.contains("match_media"));
    assert!(UI_LIQUID.contains("liquid-goo") || UI_LIQUID.contains("GOO_FILTER_ID"));
    for needle in ["set_interval", "set_timeout"] {
        assert!(!UI_LIQUID.contains(needle), "ui/liquid.rs uses `{needle}`");
    }
}

// Criterion 25
#[test]
fn the_layers_are_mounted_in_the_three_groups() {
    assert!(UI_MOD.contains("LiquidFilters"));
    assert_eq!(count(UI_MOD, "LiquidLayer"), 1, "ui/mod.rs LiquidLayer");
    assert!(UI_MOD.lines().any(|line| line.contains("LiquidLayer") && line.contains(".active")));
    assert_eq!(count(UI_SIDEBAR, "LiquidLayer"), 2, "ui/sidebar.rs LiquidLayer");
    assert!(UI_SIDEBAR.lines().any(|line| line.contains("LiquidLayer") && line.contains("aria-selected")));
    assert!(UI_SIDEBAR.lines().any(|line| line.contains("LiquidLayer") && line.contains("aria-current")));
    // No new frame or timer calls outside ui/liquid.rs.
    assert_eq!(count(UI_MOD, "request_animation_frame("), 0);
    assert_eq!(count(UI_MOD, "set_timeout("), 4);
    assert_eq!(count(UI_MOD, "set_interval("), 1);
    assert_eq!(count(UI_SIDEBAR, "request_animation_frame("), 2);
    assert_eq!(count(UI_SIDEBAR, "set_timeout("), 1);
    assert_eq!(count(UI_SIDEBAR, "set_interval("), 0);
}

// The filters are mounted once and always, not only under the lens.
#[test]
fn the_goo_filter_markup_is_hidden_from_assistive_tech() {
    assert!(UI_LIQUID.contains("aria-hidden") || UI_LIQUID.contains("aria_hidden"));
    assert!(UI_LIQUID.contains("focusable"));
    assert!(UI_LIQUID.contains("\"liquid\"") || UI_LIQUID.contains("class=\"liquid\""));
    assert!(UI_LIQUID.contains("liquid-blob") && UI_LIQUID.contains("liquid-drop"));
}

// Criterion 26
#[test]
fn the_docs_describe_the_liquid_highlight() {
    let paragraph = DOCS
        .split("\n\n")
        .find(|paragraph| paragraph.contains("prefers-reduced-motion"))
        .expect("a paragraph that mentions prefers-reduced-motion");
    assert!(paragraph.contains("Solid"), "no Solid");
    assert!(paragraph.contains("tabs"), "no project tabs");
    assert!(paragraph.contains("Board") && paragraph.contains("List"), "no Board and List switch");
    assert!(paragraph.contains("current project"), "no current project");
}
