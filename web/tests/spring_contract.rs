//! Contracts of the spring motion that can be read from the sources, the stylesheet and the docs.
//! Run with `cargo test --test spring_contract`.

use openboard_web::spring::root_properties;

const CSS: &str = include_str!("../style.css");
const SPRING: &str = include_str!("../src/spring.rs");
const UI_MENU: &str = include_str!("../src/ui/menu.rs");
const UI_SIDEBAR: &str = include_str!("../src/ui/sidebar.rs");
const UI_MOD: &str = include_str!("../src/ui/mod.rs");
const DOCS: &str = include_str!("../../docs/web/08-look-and-themes.md");

const GATE: &str = "html:not(.solid) ";
const REDUCED: &str = "@media (prefers-reduced-motion: reduce) >> ";
const OLD_MOTION: [&str; 8] = [
    ".shell",
    ".slide-next",
    ".slide-previous",
    ".loading-card",
    ".spinner",
    ".person",
    ".drop-slot",
    ".card.dragging",
];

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

/// Index and body of every top-level rule of the new Glass motion.
fn new_rules() -> Vec<(usize, String, String)> {
    rules(CSS)
        .into_iter()
        .enumerate()
        .filter(|(_, (path, _))| path.starts_with(GATE) && !path.contains(" >> "))
        .map(|(index, (path, body))| (index, path, body))
        .collect()
}

fn reduced_rules() -> Vec<(usize, String, String)> {
    rules(CSS)
        .into_iter()
        .enumerate()
        .filter_map(|(index, (path, body))| {
            path.strip_prefix(REDUCED).map(|selector| (index, selector.to_string(), body))
        })
        .collect()
}

fn declares_motion(body: &str) -> bool {
    ["animation", "animation-name", "transition", "transform"].iter().any(|name| value(body, name).is_some())
}

fn comma_parts(selector: &str) -> Vec<&str> {
    selector.split(',').map(str::trim).collect()
}

/// The last compound of one selector, without pseudo-classes.
fn subject(part: &str) -> String {
    let last = part.rsplit([' ', '>']).next().unwrap_or_default();
    let mut plain = String::new();
    let mut depth = 0;
    let mut skipping = false;
    for character in last.chars() {
        match character {
            ':' if depth == 0 => skipping = true,
            '(' => depth += 1,
            ')' => depth -= 1,
            '.' | '*' if depth == 0 => {
                skipping = false;
                plain.push(character);
            }
            _ if !skipping && depth == 0 => plain.push(character),
            _ => {}
        }
    }
    plain
}

fn count(source: &str, needle: &str) -> usize {
    source.matches(needle).count()
}

#[test]
fn should_parse_nested_rules() {
    let parsed = rules("a { x: 1; } @media (m) { b { y: 2; } }");
    assert_eq!(parsed[1].0, "@media (m) >> b");
}

// Criterion 15
#[test]
fn spring_rs_names_rust_glass_and_stays_pure() {
    for needle in ["rust-glass", "MIT", "Apache-2.0"] {
        assert!(SPRING.contains(needle), "spring.rs lacks `{needle}`");
    }
    for needle in ["web_sys", "js_sys", "leptos"] {
        assert!(!SPRING.contains(needle), "spring.rs mentions `{needle}`");
    }
}

// Criterion 16
#[test]
fn only_gated_reduced_or_old_rules_declare_animation_or_transition() {
    for (path, body) in rules(CSS) {
        if !["animation", "animation-name", "transition"].iter().any(|name| value(&body, name).is_some()) {
            continue;
        }
        if path.starts_with(GATE) && !path.contains(" >> ") {
            continue;
        }
        if path.starts_with("@media (prefers-reduced-motion: reduce)") {
            continue;
        }
        if path.starts_with('@') || path.contains(" >> ") {
            // Keyframes and other at-rules do not declare these.
            panic!("unexpected nested rule `{path}` declares motion");
        }
        assert!(
            comma_parts(&path)
                .iter()
                .all(|part| OLD_MOTION.iter().any(|old| part == old || part.starts_with(&format!("{old}:")))),
            "`{path}` declares animation or transition but is neither gated nor an old rule"
        );
    }
}

// Criterion 17
#[test]
fn every_new_motion_rule_is_repeated_under_reduced_motion() {
    let reduced = reduced_rules();
    let mut checked = 0;
    for (index, path, body) in new_rules() {
        if !declares_motion(&body) {
            continue;
        }
        checked += 1;
        let selector = path.as_str();
        let later: Vec<_> = reduced.iter().filter(|(at, found, _)| found == selector && *at > index).collect();
        assert!(!later.is_empty(), "no later reduced-motion rule for `{selector}`");
        for (_, _, calmer) in later {
            if let Some(animation) = value(calmer, "animation") {
                assert!(
                    animation == "none" || only_opacity_keyframes(&animation),
                    "`{selector}`: animation `{animation}`"
                );
            }
            if let Some(transition) = value(calmer, "transition") {
                assert!(
                    transition == "none" || transition.split(',').all(|part| part.trim().starts_with("opacity")),
                    "`{selector}`: transition `{transition}`"
                );
            }
            if let Some(transform) = value(calmer, "transform") {
                assert_eq!(transform, "none", "`{selector}`");
            }
        }
    }
    assert!(checked >= 6, "only {checked} new motion rules found");
}

/// True when every animation in the list names keyframes that declare nothing but `opacity`, at most 200 ms.
fn only_opacity_keyframes(animation: &str) -> bool {
    let all = rules(CSS);
    animation.split(',').all(|one| {
        let words: Vec<&str> = one.split_whitespace().collect();
        let Some(name) = words.first() else { return false };
        let blocks: Vec<&(String, String)> =
            all.iter().filter(|(path, _)| path.contains(&format!("@keyframes {name} >> "))).collect();
        let milliseconds = words.iter().find_map(|word| {
            word.strip_suffix("ms")
                .and_then(|n| n.parse::<f64>().ok())
                .or_else(|| word.strip_suffix('s').and_then(|n| n.parse::<f64>().ok()).map(|seconds| seconds * 1000.0))
        });
        !blocks.is_empty()
            && blocks.iter().all(|(_, body)| {
                body.split(';')
                    .filter_map(|declaration| declaration.split_once(':'))
                    .all(|(property, _)| property.trim() == "opacity")
            })
            && milliseconds.is_some_and(|ms| ms <= 200.0)
    })
}

// Criterion 18
#[test]
fn new_rules_keep_transform_and_filter_off_ancestors() {
    let banned = [".overlay", ".shell", ".sidebar", ".space-area", "main", ".page", "body", "html"];
    let allowed = [
        ".menu",
        ".all-projects",
        ".palette",
        ".dialog",
        ".panel",
        ".button",
        ".bar-button",
        ".space",
        ".slide-next",
        ".slide-previous",
        ".liquid",
    ];
    let motion = ["animation", "animation-name", "transition", "transform", "filter", "will-change"];
    let mut all = new_rules();
    all.extend(reduced_rules().into_iter().filter(|(_, selector, _)| selector.starts_with(GATE)));
    for (_, path, body) in all {
        if !motion.iter().any(|name| value(&body, name).is_some()) {
            continue;
        }
        for part in comma_parts(&path) {
            let part = part.strip_prefix(GATE).unwrap_or(part);
            let subject = subject(part);
            assert!(!banned.contains(&subject.as_str()), "`{part}` puts motion on a banned subject");
            if subject == "*" {
                let parent = part.trim_end_matches('*').trim_end().trim_end_matches('>').trim();
                assert!(
                    [".menu", ".all-projects", ".palette", ".dialog"].contains(&parent),
                    "`{part}`: `*` only directly under a popup"
                );
            } else {
                assert!(
                    allowed.iter().any(|name| subject.contains(name)),
                    "`{part}` (subject `{subject}`) is not an allowed target"
                );
            }
        }
    }
}

// Criterion 19
#[test]
fn new_animations_do_not_fill_or_repeat() {
    let mut all = new_rules();
    all.extend(reduced_rules().into_iter().filter(|(_, selector, _)| selector.starts_with(GATE)));
    for (_, path, body) in all {
        for name in ["animation", "animation-fill-mode", "animation-iteration-count"] {
            if let Some(found) = value(&body, name) {
                for word in ["forwards", "both", "infinite", "backwards"] {
                    assert!(!found.contains(word), "`{path}`: {name} has `{word}`");
                }
            }
        }
    }
}

// Criterion 20
#[test]
fn new_rules_leave_the_lens_alone() {
    for (_, path, body) in
        new_rules().into_iter().chain(reduced_rules().into_iter().filter(|(_, s, _)| s.starts_with(GATE)))
    {
        assert!(!path.contains("data-lens"), "`{path}` uses [data-lens]");
        assert!(!body.contains("backdrop-filter"), "`{path}` declares backdrop-filter");
    }
}

// Criterion 21
#[test]
fn the_stylesheet_reads_exactly_the_properties_that_are_injected() {
    let injected: Vec<String> = root_properties().into_iter().map(|(name, _)| name).collect();
    for name in &injected {
        assert!(CSS.contains(&format!("var({name}")), "style.css never reads `{name}`");
    }
    let mut rest = CSS;
    while let Some((_, after)) = rest.split_once("var(--spring-") {
        let name: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        let full = format!("--spring-{name}");
        assert!(injected.contains(&full), "style.css reads `{full}`, which is never injected");
        rest = after;
    }
}

// Criterion 22
#[test]
fn the_popup_origin_is_read_and_written() {
    let reads = new_rules().into_iter().any(|(_, path, body)| {
        path.contains(".menu")
            && path.contains(".all-projects")
            && value(&body, "transform-origin").is_some_and(|v| v.starts_with("var(--popup-origin"))
    });
    assert!(reads, "no rule reads var(--popup-origin) for .menu and .all-projects");
    for (name, source) in [("ui/menu.rs", UI_MENU), ("ui/sidebar.rs", UI_SIDEBAR)] {
        assert!(source.contains("--popup-origin"), "{name} lacks --popup-origin");
        assert!(source.contains("origin_css"), "{name} lacks origin_css");
    }
}

// Criterion 23
#[test]
fn the_page_injects_the_springs_and_the_slide_waits_for_the_sheet() {
    assert!(UI_MOD.contains("root_properties") && UI_MOD.contains("set_property"));
    assert!(UI_MOD.contains("apply_springs()"));
    assert!(UI_SIDEBAR.contains("spring::duration_ms(spring::SHEET)"));
}

// Criterion 24: the counts on main before the change.
#[test]
fn motion_adds_no_frame_or_timer_calls() {
    assert_eq!(count(UI_MENU, "request_animation_frame("), 2, "ui/menu.rs rAF");
    assert_eq!(count(UI_SIDEBAR, "request_animation_frame("), 2, "ui/sidebar.rs rAF");
    assert_eq!(count(UI_MOD, "request_animation_frame("), 0, "ui/mod.rs rAF");
    assert_eq!(count(UI_MENU, "set_timeout("), 0, "ui/menu.rs set_timeout");
    assert_eq!(count(UI_SIDEBAR, "set_timeout("), 1, "ui/sidebar.rs set_timeout");
    assert_eq!(count(UI_MOD, "set_timeout("), 4, "ui/mod.rs set_timeout");
    assert_eq!(count(UI_MENU, "set_interval("), 0, "ui/menu.rs set_interval");
    assert_eq!(count(UI_SIDEBAR, "set_interval("), 0, "ui/sidebar.rs set_interval");
    assert_eq!(count(UI_MOD, "set_interval("), 1, "ui/mod.rs set_interval");
}

// Criterion 25
#[test]
fn the_docs_describe_the_motion() {
    let paragraph = DOCS
        .split("\n\n")
        .find(|paragraph| paragraph.contains("prefers-reduced-motion"))
        .expect("a paragraph that mentions prefers-reduced-motion");
    assert!(paragraph.contains("Solid"), "the motion paragraph does not mention Solid");
}

// Spec items 9-16 that criteria 15-25 do not spell out.
#[test]
fn the_popups_spring_open_with_fallbacks() {
    let rule = new_rules()
        .into_iter()
        .find(|(_, path, body)| {
            path.contains(".menu")
                && path.contains(".palette")
                && value(body, "animation").is_some_and(|a| a.contains("scale") || a.contains("spring-pop"))
        })
        .expect("the popup animation rule");
    let animation = value(&rule.2, "animation").expect("animation");
    assert!(animation.contains("var(--spring-popover-ms, "), "{animation}");
    assert!(animation.contains("var(--spring-popover, "), "{animation}");
    assert!(animation.contains("var(--spring-smooth, "), "{animation}");
    assert!(CSS.contains("scale(0.92)"));
}

#[test]
fn popup_content_gets_the_blur_and_never_the_overlay() {
    let blur = new_rules()
        .into_iter()
        .find(|(_, _, body)| value(body, "animation").is_some_and(|a| a.contains("spring-focus")))
        .expect("the content focus rule");
    for popup in [".menu > *", ".all-projects > *", ".palette > *", ".dialog > *"] {
        assert!(blur.1.contains(popup), "{popup} is not blurred in");
    }
    assert!(!blur.1.contains(".overlay"));
    for (_, path, body) in new_rules() {
        if body.contains("blur(") {
            assert!(!path.contains(".overlay"), "`{path}`");
        }
    }
    let focus =
        rules(CSS).into_iter().find(|(path, _)| path == "@keyframes spring-focus >> from").expect("spring-focus from");
    assert!(value(&focus.1, "filter").is_some_and(|f| f.starts_with("blur(")));
}

#[test]
fn the_panel_slides_in_on_the_sheet_spring() {
    let rule = new_rules().into_iter().find(|(_, path, _)| path == &format!("{GATE}.panel")).expect("a .panel rule");
    let animation = value(&rule.2, "animation").expect("animation");
    assert!(animation.contains("var(--spring-sheet-ms, ") && animation.contains("var(--spring-sheet, "), "{animation}");
    let name = animation.split_whitespace().next().expect("a name");
    let frames =
        rules(CSS).into_iter().find(|(path, _)| path == &format!("@keyframes {name} >> from")).expect("keyframes");
    assert!(frames.1.contains("translateX"), "{}", frames.1);
}

#[test]
fn presses_shrink_and_brighten_then_rest_untransformed() {
    let targets = [".page-header .button:not(.primary)", ".space-bar .bar-button", ".space-bar .space"];
    let at_rest = new_rules()
        .into_iter()
        .find(|(_, path, _)| path == &targets.map(|t| format!("{GATE}{t}")).join(", "))
        .expect("the at-rest rule");
    let transition = value(&at_rest.2, "transition").expect("transition");
    assert!(
        transition.contains("transform var(--spring-snappy-ms, ")
            && transition.contains("filter var(--spring-snappy-ms, "),
        "{transition}"
    );
    for name in ["transform", "filter"] {
        assert!(value(&at_rest.2, name).is_none(), "at rest declares {name}");
    }
    let active = new_rules()
        .into_iter()
        .find(|(_, path, _)| path == &targets.map(|t| format!("{GATE}{t}:active")).join(", "))
        .expect("the :active rule");
    let scale: f64 = value(&active.2, "transform")
        .and_then(|t| t.strip_prefix("scale(").and_then(|t| t.strip_suffix(')')).and_then(|n| n.parse().ok()))
        .expect("scale()");
    assert!((0.9..1.0).contains(&scale), "scale {scale}");
    let brightness: f64 = value(&active.2, "filter")
        .and_then(|f| f.strip_prefix("brightness(").and_then(|f| f.strip_suffix(')')).and_then(|n| n.parse().ok()))
        .expect("brightness()");
    assert!(brightness > 1.0);
    let press = value(&active.2, "transition").expect("a press-in transition");
    for part in press.split(',') {
        let words: Vec<&str> = part.split_whitespace().collect();
        let ms: f64 =
            words.get(1).and_then(|w| w.strip_suffix("ms")).and_then(|n| n.parse().ok()).expect("a duration in ms");
        assert!(ms <= 100.0, "press-in {ms} ms");
        assert!(words.contains(&"ease-out"), "{part}");
    }
}

#[test]
fn the_project_slide_springs_in_glass_and_stays_250ms_in_solid() {
    for direction in ["next", "previous"] {
        let rule = new_rules()
            .into_iter()
            .find(|(_, path, _)| path == &format!("{GATE}.slide-{direction}"))
            .expect("slide rule");
        let animation = value(&rule.2, "animation").expect("animation");
        assert!(animation.starts_with(&format!("slide-{direction} var(--spring-sheet-ms, ")), "{animation}");
        assert!(animation.contains("var(--spring-sheet, "), "{animation}");
        let old =
            rules(CSS).into_iter().find(|(path, _)| path == &format!(".slide-{direction}")).expect("old slide rule");
        assert_eq!(value(&old.1, "animation").as_deref(), Some(&*format!("slide-{direction} 250ms ease-out")));
    }
}

#[test]
fn the_theme_dialog_springs_from_where_it_sits() {
    let wide = format!("{GATE}.dialog.theme-dialog");
    let top_right = rules(CSS).into_iter().find(|(path, _)| path == &wide).expect("theme dialog rule");
    assert_eq!(value(&top_right.1, "transform-origin").as_deref(), Some("top right"));
    let narrow = rules(CSS)
        .into_iter()
        .find(|(path, _)| path == &format!("@media (max-width: 900px) >> {wide}"))
        .expect("narrow rule");
    assert_eq!(value(&narrow.1, "transform-origin").as_deref(), Some("bottom center"));
    assert_eq!(
        rules(CSS)
            .into_iter()
            .find(|(path, _)| path == &format!("{GATE}.dialog"))
            .and_then(|(_, b)| value(&b, "transform-origin"))
            .as_deref(),
        Some("center")
    );
    assert_eq!(
        rules(CSS)
            .into_iter()
            .find(|(path, _)| path == &format!("{GATE}.palette"))
            .and_then(|(_, b)| value(&b, "transform-origin"))
            .as_deref(),
        Some("top center")
    );
}

#[test]
fn solid_gets_no_new_rule() {
    for (path, _) in rules(CSS) {
        if path.contains("spring") && path.starts_with("@keyframes") {
            continue;
        }
        assert!(!path.contains("html.solid .menu") && !path.contains("html.solid .panel"), "`{path}`");
    }
    let keyframes = ["spring-pop", "spring-fade", "spring-focus", "spring-panel"];
    for (_, path, body) in new_rules() {
        let _ = body;
        assert!(path.starts_with(GATE));
    }
    for name in keyframes {
        assert!(CSS.contains(&format!("@keyframes {name}")), "{name}");
    }
}
