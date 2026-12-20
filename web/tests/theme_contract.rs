//! Checks of the parts of the space theme, appearance, and icon spec that can be read from style.css
//! and the view sources. Acceptance criteria 1–12 are tested beside the code, under `src/`.
//! `cargo test --lib` skips this file; run it with `cargo test --test theme_contract`.

use openboard_web::theme;

const CSS: &str = include_str!("../style.css");

#[test]
fn should_give_every_token_the_light_hex_of_the_stylesheet() {
    let rules = rules(CSS);
    let light = rules
        .iter()
        .find(|(path, body)| path.contains("[data-space-mode=\"light\"]") && body.contains("--indigo"))
        .map(|(_, body)| body.clone())
        .expect("the light token block");

    for token in ["indigo", "blue", "teal", "green", "orange", "pink", "purple", "red", "yellow", "gray"] {
        let declaration = format!("--{token}: {};", theme::token_hex(token));
        assert!(light.contains(&declaration), "style.css lacks `{declaration}`");
    }
}

// Edge cases 5, 9–11 and criterion 18, as far as the sources show them

/// Every block of the stylesheet: its selector, after those of the blocks around it, and what it
/// declares itself.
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

fn declares(path: &str, declaration: &str) -> bool {
    rules(CSS).iter().any(|(found, body)| found == path && body.contains(declaration))
}

#[test]
fn should_blend_typed_copies_and_leave_the_space_colors_unregistered() {
    assert!(!CSS.contains("@property --space-color"));
    for number in 1..=3 {
        assert!(declares(&format!("@property --space-tint-{number}"), "\"<color>\""));
        assert!(declares(".shell", &format!("--space-tint-{number}: var(--space-color-{number})")));
        assert!(declares(".shell", &format!("--space-tint-{number} 250ms")));
    }
    assert!(declares("@property --space-strength", "\"<number>\""));
    assert!(declares("@property --space-grain-strength", "\"<number>\""));
    assert!(declares("@media (prefers-reduced-motion: reduce) >> .shell", "transition: none"));
}

#[test]
fn should_blur_only_through_the_token_solid_switches_off() {
    let mut blurred = 0;
    for (path, body) in rules(CSS) {
        for declaration in body.split(';') {
            let Some((name, value)) = declaration.split_once(':') else { continue };
            if name.trim().ends_with("backdrop-filter") {
                // The lens rule (Chromium only) puts its filter in front of the token, and nothing else.
                let selector = openboard_web::lens::SELECTOR;
                let apply = path == format!("html.lens:not(.solid) :where({selector})[data-lens]");
                let expected = if apply { "var(--lens) var(--glass-filter)" } else { "var(--glass-filter)" };
                assert_eq!(value.trim(), expected, "{path}");
                blurred += 1;
            }
        }
    }
    assert!(blurred > 0);
    assert!(declares("html.solid, html.solid .sidebar", "--glass-filter: none"));
    for query in ["@media (prefers-reduced-transparency: reduce)", "@supports not"] {
        let solid = rules(CSS).iter().any(|(path, body)| path.starts_with(query) && body.contains("filter: none"));
        assert!(solid, "no solid tokens under {query}");
    }
}

#[test]
fn should_never_trap_popups_inside_a_filtered_or_moved_ancestor() {
    let ancestors = [".shell", ".sidebar", ".space-bar", ".space-area", ".sidebar > .space-area"];
    for (path, body) in rules(CSS) {
        let selector = path.rsplit(" >> ").next().unwrap_or_default();
        if !selector.split(',').any(|one| ancestors.contains(&one.trim())) {
            continue;
        }
        for declaration in body.split(';') {
            let name = declaration.split(':').next().unwrap_or_default().trim();
            let traps = ["filter", "backdrop-filter", "-webkit-backdrop-filter", "transform"].contains(&name);
            assert!(!traps, "{path} declares {name}");
        }
    }
}

#[test]
fn should_leave_no_dots_or_kind_chips_behind() {
    let sources = [
        CSS,
        include_str!("../src/ui/board.rs"),
        include_str!("../src/ui/people.rs"),
        include_str!("../src/ui/planning.rs"),
    ];
    for source in sources {
        for old in ["status-dot", "legend-dot", "chip kind-", ".priority i "] {
            assert!(!source.contains(old), "`{old}` remains");
        }
    }
}
