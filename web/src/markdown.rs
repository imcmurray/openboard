//! 📝 Notes as safe HTML.
//!
//! Notes are Markdown written by anyone on the team, and the page shows the HTML. So raw HTML in a
//! note shows as text, links go only to web, mail, or in-page addresses, and images become links
//! (an image would load from wherever its address points as soon as someone opens the task).

use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd, html};

pub fn to_html(markdown: &str) -> String {
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
    let events = Parser::new_ext(markdown, options).map(|event| match event {
        Event::Html(text) | Event::InlineHtml(text) => Event::Text(text),
        Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
            Event::Start(Tag::Link { link_type, dest_url: safe_url(dest_url), title, id })
        }
        Event::Start(Tag::Image { link_type, dest_url, title, id }) => {
            Event::Start(Tag::Link { link_type, dest_url: safe_url(dest_url), title, id })
        }
        Event::End(TagEnd::Image) => Event::End(TagEnd::Link),
        other => other,
    });
    let mut output = String::new();
    html::push_html(&mut output, events);
    output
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

    #[test]
    fn should_format_headings_lists_and_emphasis() {
        assert_eq!(
            to_html("## Steps\n\n- **Reset** the *printer*\n- ~~Call~~ vendor"),
            "<h2>Steps</h2>\n<ul>\n<li><strong>Reset</strong> the <em>printer</em></li>\n<li><del>Call</del> vendor</li>\n</ul>\n"
        );
    }

    #[test]
    fn should_show_checklists_as_boxes_that_cannot_be_ticked() {
        assert_eq!(
            to_html("- [x] Backup\n- [ ] Restore"),
            "<ul>\n<li><input disabled=\"\" type=\"checkbox\" checked=\"\"/>\nBackup</li>\n<li><input disabled=\"\" type=\"checkbox\"/>\nRestore</li>\n</ul>\n"
        );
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
