//! Checks of the Liquid Glass material that can be read from style.css, and that style.css and
//! `glass.rs` agree. Run it with `cargo test --test glass_contract`.

use openboard_web::{glass, lens, theme};

const CSS: &str = include_str!("../style.css");

const SOLID: &str = "html.solid, html.solid .sidebar";
const OLD_SIX: [&str; 6] = [
    "--glass-filter: none;",
    "--glass-bg: var(--surface-raised);",
    "--glass-panel: var(--surface);",
    "--glass-row: var(--surface);",
    "--glass-bar: var(--surface);",
    "--glass-border: var(--border);",
];
const MATERIAL: [&str; 8] = [
    "--material-rim",
    "--material-rim-base",
    "--material-dark-edge",
    "--material-glow",
    "--material-inner-shadow",
    "--material-shadow-tint",
    "--material-brightness",
    "--material-contrast",
];
const NEW_TOKENS: [&str; 8] = [
    "--glass-rim",
    "--glass-rim-base",
    "--glass-dark-edge",
    "--glass-inner-glow",
    "--glass-inner-shadow",
    "--glass-edge",
    "--glass-shadow",
    "--glass-shadow-tint",
];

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

/// The body of the block whose path is exactly `path`.
fn block(path: &str) -> String {
    let found = rules(CSS).into_iter().find(|(found, _)| found == path);
    found.map(|(_, body)| body).unwrap_or_else(|| panic!("no block `{path}`"))
}

/// The body of the first block that declares `needle` and whose path starts with `prefix`.
fn block_starting(prefix: &str, needle: &str) -> String {
    rules(CSS)
        .into_iter()
        .find(|(path, body)| path.starts_with(prefix) && body.contains(needle))
        .map(|(_, body)| body)
        .unwrap_or_else(|| panic!("no block starting `{prefix}` with `{needle}`"))
}

/// The value of `name` declared in `body`.
fn value(body: &str, name: &str) -> Option<String> {
    body.split(';').find_map(|declaration| {
        let (found, value) = declaration.split_once(':')?;
        (found.trim() == name).then(|| value.trim().to_string())
    })
}

fn declared_names(body: &str, prefix: &str) -> Vec<String> {
    body.split(';')
        .filter_map(|declaration| declaration.split_once(':'))
        .map(|(name, _)| name.trim().to_string())
        .filter(|name| name.starts_with(prefix))
        .collect()
}

const LIGHT_PATH: &str = ":root, .sidebar[data-space-mode=\"light\"]";
const DARK_MEDIA_PATH: &str = "@media (prefers-color-scheme: dark) >> :root:not([data-theme=\"light\"])";
const DARK_PATH: &str = ":root[data-theme=\"dark\"], .sidebar[data-space-mode=\"dark\"]";

/// The one rule that applies the lens to the floating glass surfaces.
fn lens_apply_path() -> String {
    format!("html.lens:not(.solid) :where({})[data-lens]", lens::SELECTOR)
}

fn neutral_blocks() -> Vec<(&'static str, String)> {
    vec![
        (SOLID, block(SOLID)),
        ("reduced transparency", block_starting("@media (prefers-reduced-transparency: reduce)", "--glass-filter")),
        ("@supports not", block_starting("@supports not", "--glass-filter")),
        ("increased contrast", block_starting("@media (prefers-contrast: more)", "--glass-filter")),
        ("forced colours", block_starting("@media (forced-colors: active)", "--glass-filter")),
    ]
}

#[test]
fn should_parse_rules_like_the_theme_contract() {
    let rules = rules("a { x: 1; } @media (m) { b { y: 2; } }");
    assert_eq!(rules[0], ("a".to_string(), " x: 1; ".to_string()));
    assert_eq!(rules[1].0, "@media (m) >> b");
}

#[test]
fn should_keep_the_six_solid_declarations_verbatim() {
    for (name, body) in neutral_blocks().into_iter().take(3) {
        for declaration in OLD_SIX {
            assert!(body.contains(declaration), "{name} lacks `{declaration}`");
        }
    }
}

#[test]
fn should_declare_the_material_tokens_in_the_glass_block() {
    let glass = block(":root, .sidebar");
    for token in NEW_TOKENS {
        assert!(value(&glass, token).is_some(), "the glass block lacks {token}");
    }
    assert_eq!(value(&glass, "--glass-rim").as_deref(), Some("inset 1px 1px 0 var(--material-rim)"));
    let edge = "var(--glass-rim), var(--glass-rim-base), var(--glass-dark-edge), \
                var(--glass-inner-glow), var(--glass-inner-shadow)";
    assert_eq!(value(&glass, "--glass-edge").as_deref(), Some(edge));
    assert_eq!(value(&glass, "--glass-shadow-tint").as_deref(), Some("var(--material-shadow-tint)"));
    let shadow = value(&glass, "--glass-shadow").expect("--glass-shadow");
    assert!(!shadow.contains("var(") && !shadow.contains("rgb"), "the geometry has no colour: {shadow}");
}

#[test]
fn should_neutralise_every_glass_token_in_the_five_neutral_blocks() {
    let glass = block(":root, .sidebar");
    let tokens = declared_names(&glass, "--glass-");
    assert!(tokens.len() >= 14, "{tokens:?}");
    for (name, body) in neutral_blocks() {
        for token in &tokens {
            assert!(value(&body, token).is_some(), "{name} lacks {token}");
        }
        for token in &NEW_TOKENS[..6] {
            assert_eq!(value(&body, token).as_deref(), Some("inset 0 0 transparent"), "{name} {token}");
        }
        assert_eq!(value(&body, "--glass-shadow").as_deref(), Some("0 0 0"), "{name}");
        assert_eq!(value(&body, "--glass-shadow-tint").as_deref(), Some("0%"), "{name}");
    }
}

#[test]
fn should_switch_the_filter_off_when_contrast_or_colours_are_forced() {
    let blocks = neutral_blocks();
    for (name, body) in &blocks[3..] {
        assert_eq!(value(body, "--glass-filter").as_deref(), Some("none"), "{name}");
    }
    let contrast = &blocks[3].1;
    assert!(value(contrast, "--glass-border").expect("border").contains("var(--text)"));
    assert!(value(contrast, "--glass-border").unwrap().starts_with("color-mix("));
    let forced = &blocks[4].1;
    assert_eq!(value(forced, "--glass-border").as_deref(), Some("CanvasText"));
    for token in ["--glass-bg", "--glass-panel", "--glass-row", "--glass-bar"] {
        assert_eq!(value(forced, token).as_deref(), Some("Canvas"), "{token}");
    }
}

#[test]
fn should_put_contrast_and_forced_colours_after_the_supports_block() {
    let position = |needle: &str| CSS.find(needle).unwrap_or_else(|| panic!("no `{needle}`"));
    let supports = position("@supports not");
    assert!(position("@media (prefers-contrast: more)") > supports);
    assert!(position("@media (forced-colors: active)") > supports);
    assert!(position("@media (prefers-contrast: more)") < position("@media (forced-colors: active)"));
}

#[test]
fn should_keep_the_glass_tokens_out_of_the_mode_blocks() {
    for path in [LIGHT_PATH, DARK_MEDIA_PATH, DARK_PATH] {
        let body = block(path);
        assert!(declared_names(&body, "--glass-").is_empty(), "{path} declares a --glass- token");
        for input in MATERIAL {
            assert!(value(&body, input).is_some(), "{path} lacks {input}");
        }
    }
    let number = |path: &str, name: &str| value(&block(path), name).unwrap().parse::<f64>().unwrap();
    assert!(number(LIGHT_PATH, "--material-brightness") >= 1.0);
    for path in [DARK_MEDIA_PATH, DARK_PATH] {
        assert!(number(path, "--material-brightness") <= 1.0, "{path}");
    }
    for path in [LIGHT_PATH, DARK_MEDIA_PATH, DARK_PATH] {
        assert!(number(path, "--material-contrast") <= 1.0, "{path}");
    }
}

#[test]
fn should_give_every_surface_the_edge_and_the_tinted_shadow() {
    let tinted = "color-mix(in srgb, var(--space-tint-1) var(--glass-shadow-tint), transparent)";
    let lift =
        rules(CSS).into_iter().find(|(_, body)| value(body, "--lift").is_some()).expect("a rule declares --lift");
    assert!(value(&lift.1, "--lift").unwrap().contains(tinted));
    assert!(value(&lift.1, "--lift").unwrap().starts_with("var(--glass-shadow) "));

    let surfaces = [
        ".menu",
        ".all-projects",
        ".dialog",
        ".palette",
        ".panel",
        ".panel-header",
        ".space-bar::before",
        ".page-header .button:not(.primary)",
        ".project.selected",
        ".space-row[aria-pressed=\"true\"]",
        ".project-tabs button[aria-selected=\"true\"]",
        ".space[aria-current=\"true\"]",
        ".page-header .segmented",
    ];
    let no_drop = [".panel", ".panel-header", ".space-bar::before", ".page-header .segmented"];
    for surface in surfaces {
        let shadow = rules(CSS)
            .into_iter()
            .filter(|(path, _)| !path.contains(" >> ") && path.split(',').any(|one| one.trim() == surface))
            .filter_map(|(_, body)| value(&body, "box-shadow"))
            .next_back()
            .unwrap_or_else(|| panic!("{surface} has no box-shadow"));
        assert!(shadow.contains("var(--glass-edge)"), "{surface}: {shadow}");
        if !no_drop.contains(&surface) {
            assert!(shadow.contains("var(--lift)"), "{surface}: {shadow}");
            let all = rules(CSS);
            let lifted = all.iter().any(|(path, body)| {
                value(body, "--lift").is_some() && path.split(',').any(|one| one.trim() == surface)
            });
            assert!(lifted, "{surface} is not in the --lift selector list");
        }
    }
}

#[test]
fn should_outline_every_surface_at_2px_under_increased_contrast() {
    let outlines: Vec<(String, String)> =
        rules(CSS).into_iter().filter(|(path, _)| path.starts_with("@media (prefers-contrast: more) >> ")).collect();
    let selectors = |declaration: &str| -> String {
        let found = outlines.iter().find(|(_, body)| body.contains(declaration));
        found.unwrap_or_else(|| panic!("no outline rule with `{declaration}`")).0.clone()
    };
    let wide = selectors("border-width: 2px");
    for surface in [
        ".menu",
        ".all-projects",
        ".dialog",
        ".palette",
        ".space[aria-current=\"true\"]",
        ".page-header .button:not(.primary)",
        ".page-header .filter",
    ] {
        assert!(wide.split(',').any(|one| one.trim().ends_with(surface)), "{surface} has no 2px border");
    }
    assert!(selectors("border-left-width: 2px").ends_with(".panel"));
    assert!(selectors("border-bottom-width: 2px").ends_with(".panel-header"));
    assert!(selectors("border-top-width: 2px").ends_with(".space-bar"));
    let ring = "inset 0 0 0 2px var(--glass-border)";
    for surface in [".project.selected", ".space-row[aria-pressed=\"true\"]", "button[aria-selected=\"true\"]"] {
        assert!(selectors(ring).contains(surface), "{surface} has no 2px ring");
    }
    assert!(outlines.iter().any(|(path, body)| path.ends_with(".page-header .segmented") && body.contains(ring)));
}

#[test]
fn should_fetch_nothing() {
    let css = CSS.to_lowercase();
    for banned in ["@import", "@font-face", "url(http", "url(\"http", "url('http", "url(//", "url(\"//", "url('//"] {
        assert!(!css.contains(banned), "style.css contains `{banned}`");
    }
}

#[test]
fn should_trap_no_popup_with_the_material() {
    // The material is box-shadow layers on the surfaces: no new filter on an ancestor of a popup.
    for (path, body) in rules(CSS) {
        for declaration in body.split(';') {
            let Some((name, value)) = declaration.split_once(':') else { continue };
            if name.trim().ends_with("backdrop-filter") {
                let apply = path == lens_apply_path();
                let expected = if apply { "var(--glass-lens-filter) var(--lens)" } else { "var(--glass-filter)" };
                assert_eq!(value.trim(), expected, "{path}");
            }
        }
    }
}

// The lens (stage 2)

const LENS_PREFIX: &str = "html.lens:not(.solid) ";
const LENS_MEDIA: [&str; 3] = [
    "@media (prefers-reduced-transparency: reduce)",
    "@media (prefers-contrast: more)",
    "@media (forced-colors: active)",
];

#[test]
fn should_have_one_top_level_lens_rule_per_slot() {
    let blocks: Vec<_> = rules(CSS).into_iter().filter(|(_, body)| body.contains("url(#lens")).collect();
    assert_eq!(blocks.len(), lens::SLOTS);
    for (path, _) in &blocks {
        assert!(!path.contains(" >> "), "nested: {path}");
        assert!(path.starts_with(LENS_PREFIX), "{path}");
    }
    for k in 0..lens::SLOTS {
        let path = format!("{LENS_PREFIX}[data-lens=\"{k}\"]");
        let found: Vec<_> = blocks.iter().filter(|(found, _)| *found == path).collect();
        assert_eq!(found.len(), 1, "slot {k}");
        assert_eq!(value(&found[0].1, "--lens"), Some(format!("url(#{})", lens::filter_id(k))), "slot {k}");
    }
}

#[test]
fn should_apply_the_lens_in_exactly_one_rule() {
    let path = lens_apply_path();
    let found: Vec<_> = rules(CSS).into_iter().filter(|(found, _)| *found == path).collect();
    assert_eq!(found.len(), 1, "apply rule `{path}`");
    for name in ["backdrop-filter", "-webkit-backdrop-filter"] {
        assert_eq!(value(&found[0].1, name).as_deref(), Some("var(--glass-lens-filter) var(--lens)"), "{name}");
    }
    for banned in [".panel", ".sidebar", ".space-bar", ".space-row", ".project"] {
        assert!(!lens::SELECTOR.contains(banned), "SELECTOR contains {banned}");
    }
}

#[test]
fn should_gate_everything_lens_under_html_lens_not_solid() {
    let mentions = |text: &str| text.contains("data-lens") || text.contains("--lens") || text.contains("url(#lens");
    let mut seen = 0;
    for (path, body) in rules(CSS) {
        if mentions(&path) || mentions(&body) {
            seen += 1;
            let last = path.rsplit(" >> ").next().unwrap_or_default();
            assert!(last.starts_with(LENS_PREFIX), "ungated: {path}");
        }
    }
    assert!(seen >= lens::SLOTS + 1 + LENS_MEDIA.len(), "only {seen} lens blocks");
}

#[test]
fn should_switch_the_lens_off_for_reduced_transparency_contrast_and_forced_colours() {
    let needle = format!(":where({})[data-lens]", lens::SELECTOR);
    let apply_at = CSS.find(&format!("{LENS_PREFIX}{needle}")).expect("the apply rule");
    for media in LENS_MEDIA {
        let path = format!("{media} >> {}", lens_apply_path());
        let found: Vec<_> = rules(CSS).into_iter().filter(|(found, _)| *found == path).collect();
        assert_eq!(found.len(), 1, "{path}");
        for name in ["backdrop-filter", "-webkit-backdrop-filter"] {
            assert_eq!(value(&found[0].1, name).as_deref(), Some("var(--glass-filter)"), "{media} {name}");
        }
        // This media block's own rule: the first one after its header that is past the apply rule.
        let header_at = CSS[apply_at..].find(media).map(|at| at + apply_at).unwrap_or_else(|| panic!("{media} after"));
        let rule_at = CSS[header_at..].find(&needle).map(|at| at + header_at).expect("its lens rule");
        assert!(rule_at > apply_at, "{media}");
    }
}

#[test]
fn should_keep_the_lens_glue_free_of_frame_and_timer_loops() {
    let glue = include_str!("../src/ui/lens.rs");
    assert!(glue.contains("ResizeObserver"));
    for banned in ["request_animation_frame", "set_interval", "set_timeout"] {
        assert!(!glue.contains(banned), "ui/lens.rs mentions {banned}");
    }
}

#[test]
fn should_keep_the_lens_maths_pure_and_credited() {
    let maths = include_str!("../src/lens.rs");
    for needed in ["rust-glass", "MIT", "Apache-2.0"] {
        assert!(maths.contains(needed), "missing {needed}");
    }
    for banned in ["web_sys", "js_sys", "leptos"] {
        assert!(!maths.contains(banned), "lens.rs mentions {banned}");
    }
}

#[test]
fn should_mention_chromium_in_the_docs() {
    assert!(include_str!("../../docs/web/08-look-and-themes.md").contains("Chromium"));
}

// style.css against glass.rs

fn scheme_checks(path: &str, scheme: &glass::Scheme, tint_scale: &str) {
    let body = block(path);
    for (name, hex) in [
        ("--background", scheme.background),
        ("--surface", scheme.surface),
        ("--text", scheme.text),
        ("--muted", scheme.muted),
    ] {
        assert_eq!(value(&body, name).as_deref(), Some(hex), "{path} {name}");
    }
    assert_eq!(value(&body, "--tint-scale").as_deref(), Some(tint_scale), "{path}");
    assert_eq!(value(&body, "--material-brightness"), Some(theme::number(scheme.brightness)), "{path}");
    assert_eq!(value(&body, "--material-contrast"), Some(theme::number(scheme.contrast)), "{path}");
}

#[test]
fn should_agree_with_glass_rs_on_the_light_scheme() {
    scheme_checks(LIGHT_PATH, &glass::LIGHT, "1");
}

#[test]
fn should_agree_with_glass_rs_on_the_dark_schemes() {
    scheme_checks(DARK_PATH, &glass::DARK, "0.8");
    scheme_checks(DARK_MEDIA_PATH, &glass::DARK, "0.8");
}

#[test]
fn should_keep_every_face_at_or_above_the_thinnest_share() {
    let glass_block = block(":root, .sidebar");
    let mut equal = false;
    for token in ["--glass-bg", "--glass-panel", "--glass-row", "--glass-bar"] {
        let face = value(&glass_block, token).expect(token);
        let share: f64 = face
            .split_whitespace()
            .find_map(|word| word.trim_end_matches(',').strip_suffix('%'))
            .unwrap_or_else(|| panic!("{token} has no share: {face}"))
            .parse()
            .unwrap();
        assert!(share >= glass::THINNEST_FACE * 100.0 - 1e-9, "{token} at {share}%");
        equal |= (share - glass::THINNEST_FACE * 100.0).abs() < 1e-9;
    }
    assert!(equal, "no face token is at THINNEST_FACE");
    let filter = value(&glass_block, "--glass-filter").unwrap();
    assert!(filter.contains(&format!("saturate({})", theme::number(glass::SATURATION))));
}

// The lens, stage 2b: bend after blur, clear rim band, size-dependent strength

fn surfaces() -> Vec<&'static str> {
    lens::SELECTOR.split(", ").collect()
}

/// Top-level rules of the form `html.lens:not(.solid) :where(...)[data-lens]` that list `surface`.
fn face_rules(surface: &str) -> Vec<(String, String)> {
    rules(CSS)
        .into_iter()
        .filter(|(path, body)| {
            !path.contains(" >> ")
                && path.starts_with("html.lens:not(.solid) :where(")
                && path.ends_with(")[data-lens]")
                && path != &lens_apply_path()
                && value(body, "--lens-face").is_some()
                && path[LENS_PREFIX.len() + ":where(".len()..path.len() - ")[data-lens]".len()]
                    .split(", ")
                    .any(|one| one == surface)
        })
        .collect()
}

#[test]
fn should_apply_the_lens_after_the_blur_everywhere() {
    for (path, body) in rules(CSS) {
        for declaration in body.split(';') {
            let Some((name, value)) = declaration.split_once(':') else { continue };
            let value = value.trim();
            if name.trim().ends_with("backdrop-filter") {
                let expected = if path == lens_apply_path() {
                    "var(--glass-lens-filter) var(--lens)"
                } else {
                    "var(--glass-filter)"
                };
                assert_eq!(value, expected, "{path}");
            }
            if let Some(at) = value.find("var(--lens)") {
                let blur = value.find("var(--glass-lens-filter)").unwrap_or_else(|| panic!("{path}: {value}"));
                assert!(blur < at, "{path}: {value}");
            }
        }
    }
}

#[test]
fn should_paint_the_rim_band_in_the_apply_rule() {
    let body = block(&lens_apply_path());
    let background = value(&body, "background").expect("the apply rule declares a background");
    for token in ["var(--lens-face)", "var(--lens-rim)", "var(--lens-band)"] {
        assert!(background.contains(token), "background lacks {token}");
    }
    let rim = value(&body, "--lens-rim").expect("--lens-rim");
    assert!(rim.contains("var(--lens-face)") && rim.contains("transparent"), "{rim}");
}

#[test]
fn should_give_each_lensed_surface_one_face_and_band_rule_matching_its_own_background() {
    assert_eq!(surfaces().len(), 9);
    for surface in surfaces() {
        let found = face_rules(surface);
        assert_eq!(found.len(), 1, "{surface}: {found:?}");
        let body = &found[0].1;
        let expected = match surface {
            ".menu" | ".all-projects" | ".dialog" => "var(--glass-bg)",
            ".palette" => "var(--glass-panel)",
            _ => "var(--glass-row)",
        };
        assert_eq!(value(body, "--lens-face").as_deref(), Some(expected), "{surface}");
        // The same token as the surface's own base rule.
        let base = rules(CSS)
            .into_iter()
            .filter(|(path, body)| {
                !path.contains(" >> ")
                    && !path.starts_with(LENS_PREFIX)
                    && path.split(',').any(|one| one.trim() == surface)
                    && value(body, "background").is_some()
            })
            .filter_map(|(_, body)| value(&body, "background"))
            .next_back()
            .unwrap_or_else(|| panic!("{surface} has no base background"));
        assert_eq!(base, expected, "{surface} base background");
        assert!(value(body, "--lens-band").is_some(), "{surface}");
    }
}

#[test]
fn should_size_the_rim_band_by_surface() {
    let band = |surface: &str| -> f64 {
        let found = face_rules(surface);
        let text = value(&found[0].1, "--lens-band").expect("--lens-band");
        text.strip_suffix("px").unwrap_or_else(|| panic!("{surface}: {text}")).trim().parse().unwrap()
    };
    let mut widest: f64 = 0.0;
    for surface in [".menu", ".all-projects", ".dialog", ".palette"] {
        let n = band(surface);
        assert!((10.0..=14.0).contains(&n), "{surface}: {n}");
        widest = widest.max(n);
    }
    for surface in surfaces().into_iter().filter(|s| ![".menu", ".all-projects", ".dialog", ".palette"].contains(s)) {
        let n = band(surface);
        assert!(n > 0.0 && n < widest, "{surface}: {n}");
    }
}

#[test]
fn should_gate_every_lens_custom_property_and_lens_background() {
    for (path, body) in rules(CSS) {
        let uses = ["--lens-face", "--lens-band", "--lens-rim", "--lens"].iter().any(|n| body.contains(n));
        if uses {
            let last = path.rsplit(" >> ").next().unwrap_or_default();
            assert!(last.starts_with(LENS_PREFIX), "ungated: {path}");
        }
        if let Some(background) = value(&body, "background")
            && background.contains("--lens")
        {
            assert!(path.rsplit(" >> ").next().unwrap().starts_with(LENS_PREFIX), "ungated background: {path}");
        }
    }
}

#[test]
fn should_reset_filter_and_background_in_the_three_accessibility_blocks() {
    let apply_at = CSS.find(&format!("{LENS_PREFIX}:where({})[data-lens]", lens::SELECTOR)).expect("apply rule");
    for media in LENS_MEDIA {
        let path = format!("{media} >> {}", lens_apply_path());
        let found: Vec<_> = rules(CSS).into_iter().filter(|(found, _)| *found == path).collect();
        assert_eq!(found.len(), 1, "{path}");
        let body = &found[0].1;
        for name in ["backdrop-filter", "-webkit-backdrop-filter"] {
            assert_eq!(value(body, name).as_deref(), Some("var(--glass-filter)"), "{media} {name}");
        }
        assert_eq!(value(body, "background").as_deref(), Some("var(--lens-face)"), "{media}");
        let header_at = CSS[apply_at..].find(media).map(|at| at + apply_at).unwrap_or_else(|| panic!("{media} after"));
        let rule_at = CSS[header_at..].find(&lens_apply_path()).map(|at| at + header_at).expect("its lens rule");
        assert!(rule_at > apply_at, "{media} must come after the apply rule");
    }
}

#[test]
fn should_add_no_trapping_declaration_to_the_lens_rules() {
    let mut face_paths: Vec<String> = surfaces().into_iter().flat_map(face_rules).map(|(path, _)| path).collect();
    face_paths.push(lens_apply_path());
    for (path, body) in rules(CSS) {
        if face_paths.contains(&path) || (path.ends_with("[data-lens]") && path.contains("html.lens")) {
            for name in ["filter", "transform", "will-change", "contain", "position"] {
                assert!(value(&body, name).is_none(), "{path} declares {name}");
            }
        }
        if path.contains("::before") || path.contains("::after") {
            assert!(!path.contains("[data-lens]"), "pseudo-element on a lensed surface: {path}");
        }
    }
}

#[test]
fn should_not_carry_a_semicolon_inside_the_band_background() {
    // `value()` splits on `;`: the layered background must survive that, ending in its last layer.
    let background = value(&block(&lens_apply_path()), "background").unwrap();
    assert!(background.contains("no-repeat"), "{background}");
    assert!(background.matches("gradient(").count() >= 2, "{background}");
}

#[test]
fn should_bend_harder_and_by_size_in_the_lens_maths() {
    const { assert!(lens::DISPERSION > 0.0) };
    let cases: [(f64, f64, f64); 4] = [(200.0, 120.0, 12.0), (48.0, 200.0, 0.0), (56.0, 200.0, 0.0), (32.0, 32.0, 8.0)];
    for (w, h, r) in cases {
        let small = w.min(h) <= lens::SMALL_SIDE;
        let l = lens::Lens::for_size(w, h, r);
        let (band, peak) = if small { (lens::SMALL_BAND, lens::SMALL_PEAK) } else { (lens::BAND, lens::PEAK) };
        assert_eq!((l.band, l.peak, l.dispersion), (band, peak, lens::DISPERSION), "{w}x{h}");
        let s = lens::scales(&l);
        assert!(s.r > s.g && s.g > s.b && s.b > 0.0, "{w}x{h}");
        assert!((s.r - s.g * (1.0 + lens::DISPERSION)).abs() < 1e-9);
        assert!((s.b - s.g * (1.0 - lens::DISPERSION)).abs() < 1e-9);
    }
    assert!(lens::Lens::for_size(200.0, 120.0, 12.0).max_offset() > 12.0);
}

/// (N, the text after the blur function) of a filter value that starts with `blur(Npx)`.
fn blur_and_rest(filter: &str) -> (f64, String) {
    let inner = filter.strip_prefix("blur(").unwrap_or_else(|| panic!("no leading blur: {filter}"));
    let (n, rest) = inner.split_once("px)").unwrap_or_else(|| panic!("no px blur: {filter}"));
    (n.trim().parse().unwrap_or_else(|_| panic!("blur size: {filter}")), rest.to_string())
}

#[test]
fn should_blur_less_under_the_lens_and_change_nothing_else() {
    let bodies: Vec<String> = rules(CSS)
        .into_iter()
        .filter(|(path, body)| path == ":root, .sidebar" && body.contains("--glass-lens-filter:"))
        .map(|(_, body)| body)
        .collect();
    assert_eq!(bodies.len(), 1, "one `:root, .sidebar` block declares the token");
    let lens_filter = value(&bodies[0], "--glass-lens-filter").unwrap();
    let plain = value(&bodies[0], "--glass-filter").expect("--glass-filter beside it");
    let (lens_blur, lens_rest) = blur_and_rest(&lens_filter);
    let (plain_blur, plain_rest) = blur_and_rest(&plain);
    assert!(lens_blur <= 10.0 && lens_blur < plain_blur, "{lens_blur} vs {plain_blur}");
    assert_eq!(lens_rest, plain_rest);
}

#[test]
fn should_declare_the_lens_filter_as_none_in_the_five_neutral_blocks() {
    for (name, body) in neutral_blocks() {
        assert_eq!(value(&body, "--glass-lens-filter").as_deref(), Some("none"), "{name}");
    }
}

#[test]
fn should_use_the_lens_filter_only_in_lens_rules_and_the_plain_filter_elsewhere() {
    for (path, body) in rules(CSS) {
        for declaration in body.split(';') {
            let Some((name, value)) = declaration.split_once(':') else { continue };
            if !name.trim().ends_with("backdrop-filter") {
                continue;
            }
            let value = value.trim();
            if value.contains("--glass-lens-filter") {
                let last = path.rsplit(" >> ").next().unwrap_or_default();
                assert!(last.starts_with(LENS_PREFIX), "{path}");
                assert_eq!(value, "var(--glass-lens-filter) var(--lens)", "{path}");
            } else {
                assert_eq!(value, "var(--glass-filter)", "{path}");
            }
        }
    }
}

#[test]
fn should_keep_every_bucket_inside_its_offset_range() {
    let d = lens::DISPERSION;
    let sides: [f64; 13] = [8.0, 16.0, 24.0, 32.0, 40.0, 48.0, 56.0, 64.0, 120.0, 200.0, 400.0, 640.0, 1024.0];
    for &w in &sides {
        for &h in &sides {
            let min = w.min(h);
            for radius in [0.0, min / 4.0, min / 2.0] {
                let m = lens::Lens::for_size(w, h, radius).max_offset();
                let (lo, hi) = if min >= 56.0 {
                    (12.0, 20.0) // 16 px, with the red and blue factors applied below
                } else if min >= 24.0 {
                    (4.0, 8.0) // 6 px, likewise
                } else {
                    (f64::MIN_POSITIVE, 7.0)
                };
                for factor in if min >= 24.0 { vec![1.0, 1.0 + d, 1.0 - d] } else { vec![1.0] } {
                    let v = m * factor;
                    assert!(v >= lo && v <= hi, "{w}x{h} r{radius}: {v}");
                }
            }
        }
    }
}
