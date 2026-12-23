//! Code as HTML, with colors, and with links from the types to what they are.

use std::fmt::Write;

use asterion_syntax::{Entry, SyntaxKind, SyntaxToken};

use crate::modules::Module;
use crate::names::{self, Place};
use crate::search::Found;
use crate::website::{markup, pages};

/// What is needed to make links.
pub(super) struct Links<'website> {
    pub(super) modules: &'website [Module],
    /// Where the code is.
    pub(super) from: Place<'website>,
    /// The way to the folder of the website.
    pub(super) root: &'website str,
}

/// A block of code.
pub(super) fn block(code: &str, links: &Links<'_>) -> String {
    format!("<pre><code>{}</code></pre>\n", colored(code, links))
}

/// The name of a type, with a link if it is one of the documentation.
pub(super) fn name(name: &str, links: &Links<'_>) -> String {
    let shown = markup::escaped(name);
    match names::resolve(links.modules, links.from, None, name) {
        Some((module, item)) => {
            let address = pages::address(&Found::Item(module, item));
            format!(
                "<a href=\"{}{address}\"><code>{shown}</code></a>",
                links.root
            )
        }
        None => format!("<code>{shown}</code>"),
    }
}

fn colored(code: &str, links: &Links<'_>) -> String {
    let parsed = asterion_syntax::parse_as(Entry::Fragment, code);
    let tokens: Vec<_> = asterion_syntax::descendant_tokens(&parsed.syntax()).collect();
    let mut out = String::new();
    for (index, token) in tokens.iter().enumerate() {
        let text = markup::escaped(token.text());
        if let Some(address) = address(&tokens, index, links) {
            write!(out, "<a href=\"{}{address}\">{text}</a>", links.root).ok();
        } else if let Some(class) = class(token) {
            write!(out, "<span class=\"{class}\">{text}</span>").ok();
        } else {
            out.push_str(&text);
        }
    }
    out
}

/// Where a link from this token leads, if it names a type, an effect, or a trait.
fn address(tokens: &[SyntaxToken], index: usize, links: &Links<'_>) -> Option<String> {
    let token = tokens.get(index)?;
    if token.kind() != SyntaxKind::UpperIdent {
        return None;
    }
    let earlier = |steps: usize| tokens.get(index.checked_sub(steps)?);
    // The variants of a sum type have names of their own.
    let mut before = tokens.get(..index)?.iter().rev();
    let sign = before.find(|token| !token.kind().is_trivia());
    if sign.is_some_and(|sign| sign.kind() == SyntaxKind::Pipe) {
        return None;
    }
    let is_after_dot = earlier(1).is_some_and(|dot| dot.kind() == SyntaxKind::Dot);
    let module = earlier(2).filter(|_| is_after_dot);
    let module = module.map(SyntaxToken::text);
    if is_after_dot && module.is_none() {
        return None;
    }
    let (module, item) = names::resolve(links.modules, links.from, module, token.text())?;
    Some(pages::address(&Found::Item(module, item)))
}

/// The class of a token in the style.
fn class(token: &SyntaxToken) -> Option<&'static str> {
    let kind = token.kind();
    if kind.is_comment() {
        return Some("comment");
    }
    if asterion_syntax::is_keyword(token.text()) {
        return Some("keyword");
    }
    let is_value = [
        SyntaxKind::StringText,
        SyntaxKind::Char,
        SyntaxKind::Integer,
        SyntaxKind::Float,
    ]
    .contains(&kind);
    is_value.then_some("value")
}
