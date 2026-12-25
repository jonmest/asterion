//! The Markdown of comments as HTML: paragraphs, lists, headings, code, bold words, and links.
//! Everything else is shown as it is written.

use std::fmt::Write;

use crate::search::{self, Answer};
use crate::website::code::{self, Links};
use crate::website::pages;

/// Text for HTML.
pub(super) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            letter => out.push(letter),
        }
    }
    out
}

/// A whole comment.
pub(super) fn blocks(text: &str, links: &Links<'_>) -> String {
    let mut out = String::new();
    let mut left = text.lines().peekable();
    while let Some(line) = left.next() {
        let start = line.trim_start();
        if start.is_empty() {
            continue;
        }
        if let Some(language) = start.strip_prefix("```") {
            let inside = left.by_ref();
            let inside = inside.take_while(|line| !line.trim_start().starts_with("```"));
            let inside: Vec<_> = inside.collect();
            let inside = inside.join("\n");
            if language.trim() == "ml" {
                out.push_str(&code::block(&inside, links));
            } else {
                writeln!(out, "<pre><code>{}</code></pre>", escaped(&inside)).ok();
            }
            continue;
        }
        if start.starts_with('#') {
            let heading = start.trim_start_matches('#').trim();
            writeln!(out, "<h3>{}</h3>", self::line(heading, links)).ok();
            continue;
        }
        let is_list = item(line).is_some();
        let mut parts = vec![item(line).unwrap_or(start).to_owned()];
        while let Some(next) = left.next_if(|next| goes_on(next)) {
            match item(next) {
                Some(next) if is_list => parts.push(next.to_owned()),
                Some(_) | None => {
                    if let Some(last) = parts.last_mut() {
                        write!(last, " {}", next.trim()).ok();
                    }
                }
            }
        }
        let parts = parts.iter().map(|part| self::line(part, links));
        if is_list {
            let items = parts.map(|part| format!("<li>{part}</li>\n"));
            writeln!(out, "<ul>\n{}</ul>", items.collect::<String>()).ok();
        } else {
            writeln!(out, "<p>{}</p>", parts.collect::<String>()).ok();
        }
    }
    out
}

/// What an item of a list says.
fn item(line: &str) -> Option<&str> {
    let line = line.trim_start();
    line.strip_prefix("- ").or_else(|| line.strip_prefix("* "))
}

/// Whether a line belongs to the paragraph or the list before it.
fn goes_on(line: &str) -> bool {
    let start = line.trim_start();
    !start.is_empty() && !start.starts_with("```") && !start.starts_with('#')
}

/// Text on one line, with code, bold words, and links.
pub(super) fn line(text: &str, links: &Links<'_>) -> String {
    let mut out = String::new();
    // Every second part is code.
    for (number, part) in text.split('`').enumerate() {
        if number % 2 == 1 {
            out.push_str(&name_or_code(part, links));
        } else {
            out.push_str(&words(part));
        }
    }
    out
}

/// Text without code.
fn words(text: &str) -> String {
    let mut out = String::new();
    for (number, part) in text.split("**").enumerate() {
        let part = with_links(&escaped(part));
        if number % 2 == 1 {
            write!(out, "<b>{part}</b>").ok();
        } else {
            out.push_str(&part);
        }
    }
    out
}

/// `[text](https://...)` in text that is for HTML already. Other links would lead nowhere.
fn with_links(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('[') {
        out.push_str(before);
        let link = after.split_once("](").and_then(|(name, after)| {
            let (address, after) = after.split_once(')')?;
            address
                .starts_with("https://")
                .then_some((name, address, after))
        });
        if let Some((name, address, after)) = link {
            write!(out, "<a href=\"{address}\">{name}</a>").ok();
            rest = after;
        } else {
            out.push('[');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Code in text. If it is the name of one thing in the documentation, it is a link to it.
fn name_or_code(code: &str, links: &Links<'_>) -> String {
    let shown = format!("<code>{}</code>", escaped(code));
    let is_type = code.starts_with(|first: char| first.is_ascii_uppercase());
    if !code.contains(['.', '/']) {
        return if is_type {
            code::name(code, links)
        } else {
            shown
        };
    }
    match search::find(links.modules, code) {
        Answer::Named(found) if found.len() == 1 => {
            let address = found.first().map(pages::address).unwrap_or_default();
            format!("<a href=\"{}{address}\">{shown}</a>", links.root)
        }
        Answer::Named(_) | Answer::Known { .. } | Answer::Similar { .. } | Answer::Nothing => shown,
    }
}

#[cfg(test)]
mod tests {
    use crate::modules::ModuleText;
    use crate::names::Place;
    use crate::website::code::Links;

    // [CMD-06]
    #[test]
    fn markdown_becomes_html_and_everything_else_stays_text() {
        let text = "pub type Tea = | Tea(i32)\n\npub fn brew() -> Tea { Tea(1) }\n";
        let module = ModuleText {
            package: "shop",
            path: "shop/tea",
            text,
        };
        let modules = crate::read(&[module]);
        let from = modules.first().unwrap();
        let links = Links {
            modules: &modules,
            from: Place::of(from, None),
            root: "../",
        };
        let html = |text: &str| super::blocks(text, &links);
        assert_eq!(
            html("A `Tea` of\n**one** <b>.\n\n- a\n  b\n- [c](https://example.com)"),
            "<p>A <a href=\"../shop/tea.html#Tea\"><code>Tea</code></a> of <b>one</b> &lt;b&gt;.</p>\n\
             <ul>\n<li>a b</li>\n<li><a href=\"https://example.com\">c</a></li>\n</ul>\n"
        );
        assert_eq!(html("[x](javascript:y)"), "<p>[x](javascript:y)</p>\n");
        assert_eq!(
            html("`tea.brew` and `a.b`"),
            "<p><a href=\"../shop/tea.html#brew\"><code>tea.brew</code></a> and <code>a.b</code></p>\n"
        );
        let code = html("```text\n<x>\n```\n```ml\nlet a: Tea = \"b\"\n```");
        assert!(
            code.starts_with("<pre><code>&lt;x&gt;</code></pre>\n"),
            "{code}"
        );
        assert!(
            code.contains("<span class=\"keyword\">let</span>"),
            "{code}"
        );
        assert!(
            code.contains("<a href=\"../shop/tea.html#Tea\">Tea</a>"),
            "{code}"
        );
    }
}
