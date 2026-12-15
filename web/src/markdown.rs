//! 📝 Notes as safe HTML.
//!
//! Notes are Markdown written by anyone on the team, and the page shows the HTML. So raw HTML in a
//! note shows as text, links go only to web, mail, or in-page addresses, and images become links
//! (an image would load from wherever its address points as soon as someone opens the task).
//!
//! Two things are live: a checklist box carries its source line (`data-line`, counted from 0 on
//! `\n`) so the panel can tick it, and a work item id of a known project (`WEB-12`) becomes a link
//! (`a.task-ref`, `data-task="WEB-12"`, `href="#WEB"`) that the panel opens. Ids inside code and
//! inside other links stay text.

use std::ops::Range;

use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd, html};

/// `markdown` as HTML. `project_keys` are the keys whose ids become links (any case).
pub fn to_html(markdown: &str, project_keys: &[String]) -> String {
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
    // Inside a link or a code block, an id stays text.
    let mut plain_depth = 0_usize;
    let mut events = Vec::new();
    for (event, range) in Parser::new_ext(markdown, options).into_offset_iter() {
        match event {
            Event::Html(text) | Event::InlineHtml(text) => events.push(Event::Text(text)),
            Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
                plain_depth += 1;
                events.push(Event::Start(Tag::Link { link_type, dest_url: safe_url(dest_url), title, id }));
            }
            Event::Start(Tag::Image { link_type, dest_url, title, id }) => {
                plain_depth += 1;
                events.push(Event::Start(Tag::Link { link_type, dest_url: safe_url(dest_url), title, id }));
            }
            Event::End(TagEnd::Image | TagEnd::Link) => {
                plain_depth = plain_depth.saturating_sub(1);
                events.push(Event::End(TagEnd::Link));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                plain_depth += 1;
                events.push(Event::Start(Tag::CodeBlock(kind)));
            }
            Event::End(TagEnd::CodeBlock) => {
                plain_depth = plain_depth.saturating_sub(1);
                events.push(Event::End(TagEnd::CodeBlock));
            }
            Event::TaskListMarker(checked) => {
                let line = markdown[..range.start].matches('\n').count();
                let checked = if checked { " checked=\"\"" } else { "" };
                let title = if checked.is_empty() { "Tick" } else { "Untick" };
                events.push(Event::InlineHtml(
                    format!("<input type=\"checkbox\" class=\"check\" data-line=\"{line}\" aria-label=\"{title}\"{checked}/>\n")
                        .into(),
                ));
            }
            Event::Text(text) if plain_depth == 0 => {
                let found = task_refs(&text, project_keys);
                if found.is_empty() {
                    events.push(Event::Text(text));
                    continue;
                }
                let mut at = 0;
                for (range, id) in found {
                    if range.start > at {
                        events.push(Event::Text(text[at..range.start].to_string().into()));
                    }
                    let key = &id[..id.rfind('-').unwrap_or(id.len())];
                    events.push(Event::InlineHtml(
                        format!("<a class=\"task-ref\" href=\"#{key}\" data-task=\"{id}\">").into(),
                    ));
                    events.push(Event::Text(text[range.clone()].to_string().into()));
                    events.push(Event::InlineHtml("</a>".into()));
                    at = range.end;
                }
                if at < text.len() {
                    events.push(Event::Text(text[at..].to_string().into()));
                }
            }
            other => events.push(other),
        }
    }
    let mut output = String::new();
    html::push_html(&mut output, events.into_iter());
    output
}

/// Where `text` names a work item of one of `project_keys`: `KEY-12`, standing alone (no letter,
/// digit, `-` or `_` right before or after), with the id upper-cased.
pub fn task_refs(text: &str, project_keys: &[String]) -> Vec<(Range<usize>, String)> {
    let bytes = text.as_bytes();
    let part = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if !bytes[at].is_ascii_alphanumeric() || (at > 0 && (part(bytes[at - 1]) || bytes[at - 1] == b'-')) {
            at += 1;
            continue;
        }
        let key_end = at + bytes[at..].iter().take_while(|byte| byte.is_ascii_alphanumeric()).count();
        let dash = bytes.get(key_end) == Some(&b'-');
        let digits =
            if dash { bytes[key_end + 1..].iter().take_while(|byte| byte.is_ascii_digit()).count() } else { 0 };
        let end = key_end + 1 + digits;
        let stands_alone = bytes.get(end).is_none_or(|byte| !part(*byte) && *byte != b'-');
        if digits > 0 && stands_alone {
            let key = &text[at..key_end];
            if project_keys.iter().any(|known| known.eq_ignore_ascii_case(key)) {
                found.push((at..end, text[at..end].to_ascii_uppercase()));
            }
            at = end;
        } else {
            at = key_end.max(at + 1);
        }
    }
    found
}

const SAFE_SCHEMES: [&str; 3] = ["http", "https", "mailto"];

/// `url` when it is relative or uses a safe scheme, else `#`. Browsers ignore tabs, line breaks, and
/// other control characters inside a scheme (`java\tscript:`), so they're ignored here too.
fn safe_url(url: CowStr<'_>) -> CowStr<'_> {
    let compact: String = url.chars().filter(|character| !character.is_ascii_control() && *character != ' ').collect();
    let scheme_end = compact.find([':', '/', '?', '#']);
    match scheme_end {
        Some(end) if compact[end..].starts_with(':') => {
            if SAFE_SCHEMES.contains(&compact[..end].to_ascii_lowercase().as_str()) { url } else { "#".into() }
        }
        _ => url,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_html(markdown: &str) -> String {
        super::to_html(markdown, &["WEB".to_string(), "OB".to_string()])
    }

    #[test]
    fn should_format_headings_lists_and_emphasis() {
        assert_eq!(
            to_html("## Steps\n\n- **Reset** the *printer*\n- ~~Call~~ vendor"),
            "<h2>Steps</h2>\n<ul>\n<li><strong>Reset</strong> the <em>printer</em></li>\n<li><del>Call</del> vendor</li>\n</ul>\n"
        );
    }

    #[test]
    fn should_show_checklist_boxes_with_their_source_line() {
        assert_eq!(
            to_html("Steps\n\n- [x] Backup\n- [ ] Restore"),
            "<p>Steps</p>\n<ul>\n<li><input type=\"checkbox\" class=\"check\" data-line=\"2\" aria-label=\"Untick\" checked=\"\"/>\nBackup</li>\n<li><input type=\"checkbox\" class=\"check\" data-line=\"3\" aria-label=\"Tick\"/>\nRestore</li>\n</ul>\n"
        );
        assert!(to_html("> 1. [ ] Quoted").contains("data-line=\"0\""));
        assert!(!to_html("```\n- [ ] code\n```").contains("<input"));
    }

    #[test]
    fn should_link_ids_of_known_projects() {
        assert_eq!(
            to_html("For web-7, not XYZ-3."),
            "<p>For <a class=\"task-ref\" href=\"#WEB\" data-task=\"WEB-7\">web-7</a>, not XYZ-3.</p>\n"
        );
        assert_eq!(to_html("`WEB-7`"), "<p><code>WEB-7</code></p>\n");
        assert_eq!(to_html("[see](https://example.com) WEB-7").matches("task-ref").count(), 1);
        assert_eq!(to_html("[WEB-7](https://example.com)").matches("task-ref").count(), 0);
    }

    #[test]
    fn should_find_ids_only_where_they_stand_alone() {
        let keys = ["WEB".to_string(), "OB".to_string()];
        let ids = |text: &str| task_refs(text, &keys).into_iter().map(|(_, id)| id).collect::<Vec<_>>();
        assert_eq!(ids("WEB-12 and (OB-3), OB-4."), ["WEB-12", "OB-3", "OB-4"]);
        for none in ["XWEB-12", "WEB-12a", "WEB-", "WEB-12-3", "my_WEB-1", "WEB-1_x", "OB-1-2", "a-WEB-1"] {
            assert!(ids(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn should_show_raw_html_as_text() {
        assert_eq!(to_html("<script>alert(1)</script>"), "&lt;script&gt;alert(1)&lt;/script&gt;");
        assert_eq!(
            to_html("Hi <img src=x onerror=alert(1)> there"),
            "<p>Hi &lt;img src=x onerror=alert(1)&gt; there</p>\n"
        );
    }

    #[test]
    fn should_keep_web_mail_and_relative_links() {
        assert_eq!(to_html("[docs](https://example.com/a)"), "<p><a href=\"https://example.com/a\">docs</a></p>\n");
        assert_eq!(to_html("[mail](mailto:it@example.com)"), "<p><a href=\"mailto:it@example.com\">mail</a></p>\n");
        assert_eq!(to_html("[top](#steps)"), "<p><a href=\"#steps\">top</a></p>\n");
        assert_eq!(to_html("[page](notes/a:b)"), "<p><a href=\"notes/a:b\">page</a></p>\n");
    }

    #[test]
    fn should_neutralize_script_links_however_they_are_written() {
        for url in ["javascript:alert(1)", "JavaScript:alert(1)", "java%09script:alert(1)", "data:text/html,x"] {
            let html = to_html(&format!("[x]({url})"));
            assert!(!html.contains("href=\"j") && !html.contains("href=\"J") && !html.contains("href=\"d"), "{html}");
        }
        assert_eq!(to_html("[x](<java\tscript:alert(1)>)"), "<p><a href=\"#\">x</a></p>\n");
        assert_eq!(to_html("[x](javascript:alert(1))"), "<p><a href=\"#\">x</a></p>\n");
    }

    #[test]
    fn should_turn_images_into_links() {
        assert_eq!(
            to_html("![diagram](https://example.com/d.png)"),
            "<p><a href=\"https://example.com/d.png\">diagram</a></p>\n"
        );
    }

    #[test]
    fn should_escape_code() {
        assert_eq!(to_html("`<b>`"), "<p><code>&lt;b&gt;</code></p>\n");
    }
}
