//! The changelog's Markdown (headings, lists, paragraphs, **bold**, `code`) as HTML; everything else is escaped.
//!
//! Upstream: src/renderer/renderer.js (renderMarkdown, and the heading the Changelog button leaves out).

use super::util::{is_line_end, is_space, trim};
use crate::dom::escape_html;

/// `**bold**` becomes <strong>: two stars, at least one character, and the next two stars on the same line.
fn bold(escaped: &str) -> String {
    let mut out = String::with_capacity(escaped.len());
    let mut rest = escaped;
    'search: while let Some(open) = rest.find("**") {
        let inside = &rest[open + 2..];
        // The first character belongs to the bold text whatever it is (also a star); the stars that end it come after.
        let mut characters = inside.char_indices();
        if characters.next().is_some_and(|(_, first)| !is_line_end(first)) {
            for (at, character) in characters {
                if inside[at..].starts_with("**") {
                    out.push_str(&rest[..open]);
                    out.push_str("<strong>");
                    out.push_str(&inside[..at]);
                    out.push_str("</strong>");
                    rest = &inside[at + 2..];
                    continue 'search;
                }
                if is_line_end(character) {
                    break;
                }
            }
        }
        // No bold text starts at these stars: the search goes on one character further.
        out.push_str(&rest[..=open]);
        rest = &rest[open + 1..];
    }
    out.push_str(rest);
    out
}

/// Code spans as they are; **bold** only outside them. Everything is escaped first.
fn inline(value: &str) -> String {
    let mut out = String::new();
    // Where the text outside code spans begins, and where the search for the next span goes on.
    let (mut plain, mut from) = (0, 0);
    // A code span: a backtick, at least one character that is none, and a backtick.
    while let Some(open) = value[from..].find('`').map(|at| from + at) {
        match value[open + 1..].find('`') {
            // Two backticks in a row: the second one may open a span.
            Some(0) => from = open + 1,
            Some(length) => {
                let close = open + 1 + length;
                out.push_str(&bold(&escape_html(&value[plain..open])));
                out.push_str("<code>");
                out.push_str(&escape_html(&value[open + 1..close]));
                out.push_str("</code>");
                plain = close + 1;
                from = plain;
            }
            None => break,
        }
    }
    out.push_str(&bold(&escape_html(&value[plain..])));
    out
}

/// `# Title` to `### Title`: the number of #, and the title.
fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.chars().take_while(|character| *character == '#').count();
    let title = line[level..].trim_start_matches(is_space);
    ((1..=3).contains(&level) && title.len() < line.len() - level && !title.contains(is_line_end)).then_some((level, title))
}

/// `- item`, indented or not: the item.
fn item(line: &str) -> Option<&str> {
    let after_dash = line.trim_start_matches(is_space).strip_prefix('-')?;
    let item = after_dash.trim_start_matches(is_space);
    (item.len() < after_dash.len() && !item.contains(is_line_end)).then_some(item)
}

pub fn render_markdown(text: &str) -> String {
    let mut html: Vec<String> = Vec::new();
    let mut list = false;
    let mut paragraph: Vec<&str> = Vec::new();
    fn flush(html: &mut Vec<String>, list: &mut bool, paragraph: &mut Vec<&str>) {
        if !paragraph.is_empty() {
            html.push(format!("<p>{}</p>", inline(&paragraph.join(" "))));
            paragraph.clear();
        }
        if *list {
            html.push("</ul>".into());
            *list = false;
        }
    }
    for line in text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)) {
        if let Some((level, title)) = heading(line) {
            flush(&mut html, &mut list, &mut paragraph);
            let level = level + 1; // # → h2 (the dialog has its own title)
            html.push(format!("<h{level}>{}</h{level}>", inline(title)));
        } else if let Some(item) = item(line) {
            if !paragraph.is_empty() {
                html.push(format!("<p>{}</p>", inline(&paragraph.join(" "))));
                paragraph.clear();
            }
            if !list {
                html.push("<ul>".into());
                list = true;
            }
            html.push(format!("<li>{}</li>", inline(item)));
        } else if trim(line).is_empty() {
            flush(&mut html, &mut list, &mut paragraph);
        } else if list {
            // a wrapped list item
            if let Some(last) = html.last_mut() {
                last.truncate(last.len().saturating_sub("</li>".len()));
                last.push_str(&format!(" {}</li>", inline(trim(line))));
            }
        } else {
            paragraph.push(trim(line));
        }
    }
    flush(&mut html, &mut list, &mut paragraph);
    html.join("\n")
}

/// The changelog without the file's "# Changelog" heading (the dialog has its own title).
pub fn without_title(text: &str) -> &str {
    let after_title = || {
        let title = text.strip_prefix('#')?;
        let title = title.strip_prefix(is_space)?.trim_start_matches(is_space).strip_prefix("Changelog")?;
        // The white space after the title, up to its last line break.
        let space = &title[..title.len() - title.trim_start_matches(is_space).len()];
        Some(&title[space.rfind('\n')? + 1..])
    };
    after_title().unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changelog_becomes_headings_lists_and_paragraphs() {
        let text = "## 1.0.6 (Herbert)\n\nA paragraph\nover two lines, with **bold** and `code <b>`.\n\n- One item\n  wrapped onto a second line\n- Another, with `**no bold**` & more\nUpdating: nothing to do.\n\n### Smaller\n#### Not a heading\n";
        assert_eq!(
            render_markdown(text),
            [
                "<h3>1.0.6 (Herbert)</h3>",
                "<p>A paragraph over two lines, with <strong>bold</strong> and <code>code &lt;b&gt;</code>.</p>",
                "<ul>",
                "<li>One item wrapped onto a second line</li>",
                "<li>Another, with <code>**no bold**</code> &amp; more Updating: nothing to do.</li>",
                "</ul>",
                "<h4>Smaller</h4>",
                "<p>#### Not a heading</p>",
            ]
            .join("\n")
        );
    }

    #[test]
    fn a_paragraph_before_a_list_ends_there() {
        assert_eq!(render_markdown("Text\n- item\r\n\r\n# Title"), "<p>Text</p>\n<ul>\n<li>item</li>\n</ul>\n<h2>Title</h2>");
        assert_eq!(render_markdown(""), "");
        assert_eq!(render_markdown("#no heading\n-no item"), "<p>#no heading -no item</p>");
        assert_eq!(render_markdown("  - indented"), "<ul>\n<li>indented</li>\n</ul>");
        assert_eq!(render_markdown("#   "), "<h2></h2>");
    }

    #[test]
    fn bold_and_code_are_told_apart() {
        assert_eq!(inline("a **b** c **d**"), "a <strong>b</strong> c <strong>d</strong>");
        assert_eq!(inline("***a***"), "<strong>*a</strong>*");
        assert_eq!(inline("****"), "****");
        assert_eq!(inline("** **"), "<strong> </strong>");
        assert_eq!(inline("**open"), "**open");
        assert_eq!(inline("`a` and ``b`` and `c"), "<code>a</code> and `<code>b</code><code> and </code>c");
        assert_eq!(inline("``b`` and c"), "`<code>b</code>` and c");
        assert_eq!(inline("`**x**` **`y`**"), "<code>**x**</code> **<code>y</code>**");
        assert_eq!(inline("<i> \"q\" 'r'"), "&lt;i&gt; &quot;q&quot; &#39;r&#39;");
        assert_eq!(inline("**ü** `é`"), "<strong>ü</strong> <code>é</code>");
        // Bold reaches over backticks that open no code span.
        assert_eq!(inline("a **b `` c** d"), "a <strong>b `` c</strong> d");
    }

    #[test]
    fn the_files_title_is_left_out() {
        assert_eq!(without_title("# Changelog\n\n## 1.0\n"), "## 1.0\n");
        assert_eq!(without_title("#  Changelog  \n## 1.0\n"), "## 1.0\n");
        assert_eq!(without_title("# Changelog"), "# Changelog");
        assert_eq!(without_title("#Changelog\n"), "#Changelog\n");
        assert_eq!(without_title("## 1.0\n# Changelog\n"), "## 1.0\n# Changelog\n");
        assert_eq!(without_title("# Changelog of things\n"), "# Changelog of things\n");
    }
}
