//! Checks of the stacking between the page header, the loading cover and the task panel that can be
//! read from style.css. Run it with `cargo test --test panel_contract`.

const CSS: &str = include_str!("../style.css");

const HEADER: &str = ".page > .page-header";
const RAISED_HEADER: &str = ".page:has(.page-loading) > .page-header";
const COVER: &str = ".page-loading";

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

/// The value of `name` declared in `body`.
fn value(body: &str, name: &str) -> Option<String> {
    body.split(';').find_map(|declaration| {
        let (found, value) = declaration.split_once(':')?;
        (found.trim() == name).then(|| value.trim().to_string())
    })
}

/// The integer z-index of the top-level rule `path`.
fn z_index(path: &str) -> i32 {
    let body = rules(CSS)
        .into_iter()
        .find(|(found, _)| found == path)
        .map(|(_, body)| body)
        .unwrap_or_else(|| panic!("no rule `{path}`"));
    let found = value(&body, "z-index").unwrap_or_else(|| panic!("`{path}` has no z-index"));
    found.parse().unwrap_or_else(|_| panic!("the z-index of `{path}` is `{found}`, not an integer"))
}

#[test]
fn should_leave_the_page_header_without_a_z_index() {
    let all = rules(CSS);
    let relative =
        all.iter().any(|(path, body)| path == HEADER && value(body, "position").as_deref() == Some("relative"));
    assert!(relative, "`{HEADER}` must declare `position: relative`");
    for (path, body) in &all {
        let selectors = path.rsplit(" >> ").next().unwrap_or_default();
        let plain_header = selectors.split(',').any(|selector| [".page-header", HEADER].contains(&selector.trim()));
        if plain_header {
            assert_eq!(value(body, "z-index"), None, "`{path}` sets a z-index");
        }
    }
}

#[test]
fn should_raise_the_page_header_above_the_loading_cover() {
    let header = z_index(RAISED_HEADER);
    let cover = z_index(COVER);
    assert!(header > cover, "the header ({header}) must be above the loading cover ({cover})");
}

#[test]
fn should_keep_the_narrow_panel_and_the_cover_at_their_levels() {
    let path = "@media (max-width: 900px) >> .panel";
    let panel = rules(CSS)
        .into_iter()
        .filter(|(found, _)| found == path)
        .map(|(_, body)| body)
        .find(|body| value(body, "position").is_some())
        .unwrap_or_else(|| panic!("no rule `{path}` with a position"));
    assert_eq!(value(&panel, "position").as_deref(), Some("fixed"));
    assert_eq!(value(&panel, "z-index").as_deref(), Some("5"));
    assert_eq!(z_index(COVER), 5);
}

#[test]
fn should_keep_header_menus_above_the_panel() {
    assert!(z_index(".menu") > 5, "`.menu` must be above the panel");
}
