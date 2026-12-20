//! Checks that a Done item's priority glyph is drawn in the muted gray.

use openboard_web::glyphs;
use openboard_web::model::{Priority, Status};

const STYLE: &str = include_str!("../style.css");
const BOARD: &str = include_str!("../src/ui/board.rs");
const DOCS: &str = include_str!("../../docs/web/04-board-and-list.md");

#[test]
fn should_add_muted_class_for_done_of_every_priority() {
    for p in Priority::ALL {
        assert_eq!(
            glyphs::priority_class(p, Status::Done),
            format!("priority priority-{} priority-muted", p.word())
        );
    }
}

#[test]
fn should_not_mute_open_statuses() {
    for p in Priority::ALL {
        for s in [Status::Backlog, Status::Todo, Status::Doing] {
            let class = glyphs::priority_class(p, s);
            assert_eq!(class, format!("priority priority-{}", p.word()));
            assert!(!class.contains("priority-muted"));
        }
    }
}

#[test]
fn should_name_the_muted_class() {
    assert_eq!(glyphs::PRIORITY_MUTED_CLASS, "priority-muted");
    assert_eq!(glyphs::priority_class(Priority::High, Status::Done), "priority priority-high priority-muted");
    assert_eq!(glyphs::priority_class(Priority::High, Status::Todo), "priority priority-high");
}

#[test]
fn should_style_muted_priority_with_the_palette_variable() {
    let mut found = false;
    for (at, _) in STYLE.match_indices(".priority-muted") {
        let rest = &STYLE[at..];
        let open = match rest.find('{') {
            Some(i) => i,
            None => continue,
        };
        let close = rest[open..].find('}').expect("a closed rule") + open;
        // The selector must be the one before this brace, not a later rule.
        if rest[..open].contains('}') {
            continue;
        }
        let body = &rest[open + 1..close];
        if !body.contains("color: var(--muted)") {
            continue;
        }
        found = true;
        let lower = body.to_lowercase();
        assert!(!lower.contains('#'), "hex colour in {body}");
        for lit in ["rgb(", "rgba(", "hsl(", "hsla("] {
            assert!(!lower.contains(lit), "{lit} in {body}");
        }
        for name in ["white", "black", "gray", "grey", "red", "blue", "orange", "yellow", "green"] {
            assert!(!lower.contains(name), "named colour {name} in {body}");
        }
    }
    assert!(found, "no .priority-muted rule with color: var(--muted)");
}

#[test]
fn should_build_priority_icon_class_with_priority_class() {
    assert!(BOARD.contains("priority_class("));
    assert!(BOARD.contains("<PriorityIcon") && BOARD.contains("status=data.status"));
    assert!(!BOARD.contains("format!(\"priority priority-{}\""));
}

#[test]
fn should_keep_priority_icon_label_and_title() {
    assert!(BOARD.contains("aria-label=priority.title()"));
    assert!(BOARD.contains("title=priority.title()"));
}

#[test]
fn should_document_the_gray_done_icon() {
    let lower = DOCS.to_lowercase();
    let ok = lower.lines().any(|l| l.contains("priority") && (l.contains("gray") || l.contains("muted")));
    assert!(ok, "docs do not mention a gray priority icon on Done items");
}
