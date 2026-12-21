//! Titles, places and notes may hold HTML from Proton's own forms. This is only for telling whether one changed, so
//! both sides go through the same rules; nothing here is meant to make foreign HTML safe to show.
//!
//! Upstream: @proton/shared/lib/calendar/sanitize.ts as trimmed in client/vendor; @proton/sanitize/escape.ts.

use std::sync::LazyLock;

use regex::{Captures, Regex};

const TAGS: &str = " a abbr acronym address applet area article aside audio b base basefont bdi bdo big blockquote body br button canvas caption cite code col colgroup data datalist dd del details dfn dialog dir div dl dt em embed fieldset figcaption figure font footer form frame frameset h1 h2 h3 h4 h5 h6 head header hr html i iframe img input ins kbd label legend li link main map mark meta meter nav noframes noscript object ol optgroup option output p param picture pre progress q rp rt ruby s samp script section select small source span strike strong style sub summary sup svg table tbody td template textarea tfoot th thead time title tr track tt u ul var video wbr ";

fn escaped(text: &str) -> String {
    text.replace('<', "&lt;").replace('>', "&gt;")
}

/// `<` and `>` that are not part of an HTML tag.
pub fn escape_invalid_tags(text: &str) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"</?([a-zA-Z][a-zA-Z0-9]*)(?-u:\b)[^>]*>").expect("pattern"));
    let mut out = String::new();
    let mut last = 0;
    for found in TAG.captures_iter(text) {
        let Some(all) = found.get(0) else { continue };
        out.push_str(&escaped(&text[last..all.start()]));
        let known = TAGS.contains(&format!(" {} ", found[1].to_lowercase()));
        out.push_str(&if known { all.as_str().to_string() } else { escaped(all.as_str()) });
        last = all.end();
    }
    out + &escaped(&text[last..])
}

/// The text without tags: links become their address, line breaks and the ends of blocks new lines.
fn without_tags(text: &str) -> String {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<a(?-u:\b)[^>]*?(?-u:\b)href\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))[^>]*>.*?</a>"#).expect("pattern"));
    static BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>|</(?:p|div|li|ul|ol|h[1-6]|blockquote|tr|pre)>").expect("pattern"));
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").expect("pattern"));
    let html = escape_invalid_tags(text);
    let html = LINK.replace_all(&html, |found: &Captures| [1, 2, 3].iter().find_map(|&group| found.get(group)).map_or(String::new(), |address| address.as_str().to_string()));
    let html = BREAK.replace_all(&html, "\n");
    let html = TAG.replace_all(&html, "");
    [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&apos;", "'"), ("&nbsp;", " "), ("&amp;", "&")].iter().fold(html.into_owned(), |text, (from, to)| text.replace(from, to))
}

/// What of a text counts when two are compared.
pub fn comparable(text: &str) -> String {
    let unescaped = [("&amp;", "&"), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'")].iter().fold(text.trim().to_string(), |text, (from, to)| text.replace(from, to));
    without_tags(&unescaped).trim().to_string()
}
