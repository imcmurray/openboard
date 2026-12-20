//! Contracts of Web Glass stage 5 (idle-quiet lens and liquid glue, docs, credits, screenshots).
//! Run with `cargo test --test glass_stage5_contract`.

const UI_LENS: &str = include_str!("../src/ui/lens.rs");
const UI_LIQUID: &str = include_str!("../src/ui/liquid.rs");
const LENS: &str = include_str!("../src/lens.rs");
const SPRING: &str = include_str!("../src/spring.rs");
const INDICATOR: &str = include_str!("../src/indicator.rs");
const README: &str = include_str!("../../README.md");
const AGENTS: &str = include_str!("../../AGENTS.md");
const LOOK: &str = include_str!("../../docs/web/08-look-and-themes.md");
const FAQ: &str = include_str!("../../docs/web/11-faq-troubleshooting.md");

const SHOT_NAMES: [&str; 9] = [
    "appearance-menu",
    "space-jp-dark",
    "theme-editor",
    "board-light",
    "board-panel",
    "card-menu",
    "home-dark",
    "home-light",
    "palette-commands",
];

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn now(path: &str) -> Vec<u8> {
    std::fs::read(root().join(path)).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

/// Canvas size from the VP8, VP8L or VP8X header.
fn webp_size(b: &[u8]) -> (u32, u32) {
    assert!(b.len() > 30, "too short for a WebP");
    assert_eq!(&b[0..4], b"RIFF");
    assert_eq!(&b[8..12], b"WEBP");
    match &b[12..16] {
        b"VP8X" => {
            let w = 1 + (b[24] as u32 | (b[25] as u32) << 8 | (b[26] as u32) << 16);
            let h = 1 + (b[27] as u32 | (b[28] as u32) << 8 | (b[29] as u32) << 16);
            (w, h)
        }
        b"VP8L" => {
            assert_eq!(b[20], 0x2f);
            let bits = b[21] as u32 | (b[22] as u32) << 8 | (b[23] as u32) << 16 | (b[24] as u32) << 24;
            ((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1)
        }
        b"VP8 " => {
            let w = (b[26] as u32 | (b[27] as u32) << 8) & 0x3fff;
            let h = (b[28] as u32 | (b[29] as u32) << 8) & 0x3fff;
            (w, h)
        }
        other => panic!("unknown WebP chunk {other:?}"),
    }
}

/// The text of a heading section, up to the next heading of the same or higher level.
fn section<'a>(doc: &'a str, heading: &str) -> &'a str {
    let level = heading.chars().take_while(|c| *c == '#').count();
    let start = doc
        .lines()
        .scan(0usize, |pos, line| {
            let at = *pos;
            *pos += line.len() + 1;
            Some((at, line))
        })
        .find(|(_, line)| line.trim_end() == heading)
        .unwrap_or_else(|| panic!("heading {heading} missing"))
        .0;
    let body = &doc[start..];
    let mut pos = 0;
    for line in body.lines() {
        let l = line.chars().take_while(|c| *c == '#').count();
        if pos > 0 && l > 0 && l <= level && line.starts_with(&"#".repeat(l)) && line[l..].starts_with(' ') {
            return &body[..pos];
        }
        pos += line.len() + 1;
    }
    body
}

fn fn_body<'a>(src: &'a str, signature: &str) -> &'a str {
    let at = src.find(signature).unwrap_or_else(|| panic!("{signature} missing"));
    let rest = &src[at..];
    let end = rest[1..].find("\nfn ").or_else(|| rest[1..].find("\npub fn ")).map_or(rest.len(), |i| i + 1);
    &rest[..end]
}

// Criterion 4
#[test]
fn lens_glue_defines_the_helpers_and_gates_scan() {
    assert!(UI_LENS.contains("fn worth_scanning("));
    assert!(UI_LENS.contains("fn solid()"));
    assert!(UI_LENS.contains("fn size_all("));
    assert!(UI_LENS.contains("worth_scanning("), "callback must call worth_scanning");
    assert!(UI_LENS.contains("document_element"), "observes <html>");
    assert!(UI_LENS.contains("attributeFilter") || UI_LENS.contains("attribute_filter"));
    for banned in ["request_animation_frame", "set_timeout", "set_interval"] {
        assert!(!UI_LENS.contains(banned), "ui/lens.rs must not use {banned}");
    }
}

#[test]
fn lens_observer_keeps_its_attribute_filter() {
    assert!(UI_LENS.contains("aria-current"));
    assert!(UI_LENS.contains("\"class\""));
}

// Criterion 5
#[test]
fn size_element_checks_solid_before_building_maps() {
    let body = fn_body(UI_LENS, "fn size_element(");
    let solid = body.find("solid()").expect("size_element calls solid()");
    for later in ["bucket_of", "acquire", "write_filter"] {
        if let Some(i) = body.find(later) {
            assert!(solid < i, "solid() must come before {later}");
        }
    }
}

// Criterion 6
#[test]
fn liquid_glue_gates_refresh_and_keeps_timers_out() {
    assert!(UI_LIQUID.contains("fn worth_refreshing("));
    assert!(UI_LIQUID.matches("worth_refreshing(").count() >= 2, "callback must call it");
    assert!(!UI_LIQUID.contains("set_timeout"));
    assert!(!UI_LIQUID.contains("set_interval"));
}

// Behaviour 9: the write cache is reset on close and teardown
#[test]
fn liquid_caches_what_it_wrote_and_resets_it() {
    assert!(UI_LIQUID.contains("written"));
    let close = fn_body(UI_LIQUID, "fn close(");
    assert!(close.contains("written"), "close() resets the cache");
    let teardown = fn_body(UI_LIQUID, "fn teardown(");
    assert!(teardown.contains("written"), "teardown() resets the cache");
}

// Criterion 7
#[test]
fn every_porting_file_credits_rust_glass() {
    for (name, src) in [
        ("lens.rs", LENS),
        ("spring.rs", SPRING),
        ("indicator.rs", INDICATOR),
        ("ui/liquid.rs", UI_LIQUID),
        ("ui/lens.rs", UI_LENS),
    ] {
        for word in ["rust-glass", "MIT", "Apache-2.0"] {
            assert!(src.contains(word), "{name} lacks {word}");
        }
    }
}

// Criterion 8
#[test]
fn readme_license_section_credits_rust_glass() {
    let license = section(README, "## License");
    for word in ["rust-glass", "MIT", "Apache-2.0"] {
        assert!(license.contains(word), "README License lacks {word}");
    }
    assert!(license.contains("[MIT](LICENSE)"));
}

// Criterion 9
#[test]
fn lens_selector_leaves_out_the_panel_and_sidebar() {
    assert!(LENS.contains("pub const SELECTOR"));
    assert!(!openboard_web::lens::SELECTOR.contains(".panel"));
    assert!(!openboard_web::lens::SELECTOR.contains(".sidebar"));
}

// Criterion 10
#[test]
fn look_doc_has_one_glass_section_with_its_parts() {
    let headings = LOOK.lines().filter(|l| l.trim_start_matches('#').trim() == "Glass" && l.starts_with('#')).count();
    assert_eq!(headings, 1);
    assert!(LOOK.lines().any(|l| l == "### Glass"));
    let glass = section(LOOK, "### Glass");
    for word in ["Chromium", "Firefox", "Safari", "spring", "Board", "List", "tabs", "current project"] {
        assert!(glass.contains(word), "Glass section lacks {word}");
    }
    let interface = LOOK.find("### Interface").expect("Interface heading");
    let glass_at = LOOK.find("### Glass").unwrap();
    let solid_img = LOOK.find("solid-look.webp").expect("solid image");
    assert!(interface < glass_at && glass_at < solid_img, "Glass sits after Interface, before the image");
}

#[test]
fn look_doc_keeps_the_liquid_paragraph_words() {
    assert!(LOOK.contains("Chromium"));
    let para = LOOK
        .split("\n\n")
        .find(|p| p.contains("prefers-reduced-motion") && p.contains("current project"))
        .expect("paragraph with prefers-reduced-motion and current project");
    for word in ["Solid", "tabs", "Board", "List"] {
        assert!(para.contains(word), "paragraph lacks {word}");
    }
}

// Criterion 11
#[test]
fn solid_by_itself_section_covers_the_cases_and_reduced_motion() {
    let s = section(LOOK, "### When Solid applies by itself");
    for word in [
        "prefers-reduced-transparency",
        "backdrop-filter",
        "prefers-contrast: more",
        "forced-colors: active",
        "lens",
        "liquid",
    ] {
        assert!(s.contains(word), "section lacks {word}");
    }
    let lower = s.to_lowercase();
    assert!(lower.contains("reduced motion"), "mentions reduced motion");
    assert!(lower.contains("does not switch to solid"), "says reduced motion does not switch to Solid");
    assert!(lower.contains("glass"), "says glass stays");
}

// Criterion 13
#[test]
fn faq_has_the_glass_speed_entry_with_real_numbers() {
    let entry = section(FAQ, "### Is Glass slow on older or office computers?");
    assert!(entry.contains("Solid"));
    assert!(entry.contains("08-look-and-themes.md#glass"));
    for bad in ["TBD", "XX", "TODO"] {
        assert!(!entry.contains(bad), "placeholder {bad}");
    }
    let ms = entry
        .match_indices("ms")
        .filter(|(i, _)| entry[..*i].trim_end().chars().last().is_some_and(|c| c.is_ascii_digit()))
        .count();
    assert!(ms >= 2, "needs at least two numbers with ms, found {ms}");
    let look = FAQ.find("## Look and layout").expect("Look and layout");
    let at = FAQ.find("### Is Glass slow").unwrap();
    assert!(look < at);
    assert!(FAQ.contains("The menus are hard to read over the colors."));
}

// Criterion 14
#[test]
fn the_glass_screenshots_are_1440x900() {
    for name in SHOT_NAMES {
        let path = format!("docs/web/img/{name}.webp");
        let bytes = now(&path);
        assert_eq!(webp_size(&bytes), (1440, 900), "{name} size");
    }
}

// Criterion 16
#[test]
fn agents_md_has_one_glass_bullet() {
    let marker = "<!-- The app's built-in guide";
    let below = &AGENTS[AGENTS.find(marker).unwrap()..];
    let bullets: Vec<&str> = below.lines().filter(|l| l.starts_with("- Glass:")).collect();
    assert_eq!(bullets.len(), 1, "exactly one `- Glass:` bullet");
    let lines: Vec<&str> = below.lines().collect();
    let solid = lines.iter().position(|l| l.starts_with("- Glass and solid:")).expect("Glass and solid bullet");
    let glass = lines.iter().position(|l| l.starts_with("- Glass:")).unwrap();
    assert!(glass > solid, "Glass bullet after Glass and solid");
    assert!(
        lines[solid + 1..glass].iter().all(|l| l.starts_with(' ') || l.is_empty()),
        "Glass bullet directly follows Glass and solid (modulo continuation lines)"
    );
    let bullet: String = lines[glass..]
        .iter()
        .enumerate()
        .take_while(|(i, l)| *i == 0 || l.starts_with(' '))
        .map(|(_, l)| *l)
        .collect::<Vec<_>>()
        .join("\n");
    for word in [
        "glass.rs",
        "lens.rs",
        "html.lens",
        "Chromium",
        "spring.rs",
        "indicator.rs",
        "ui/liquid.rs",
        "html:not(.solid)",
        "reduced-motion",
        "reduced-transparency",
        "contrast",
        "forced-colors",
    ] {
        assert!(bullet.contains(word), "Glass bullet lacks {word}");
    }
}

#[test]
fn agents_web_bullet_lists_lens_and_indicator() {
    let below = &AGENTS[AGENTS.find("<!-- The app's built-in guide").unwrap()..];
    let web = below.lines().find(|l| l.starts_with("- `web/`")).expect("web bullet");
    assert!(web.contains("lens.rs") && web.contains("indicator.rs"), "{web}");
}
