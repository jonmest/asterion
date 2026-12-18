//! The page that lists what the standard library offers.

use std::fmt::Write;

use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::Result;
use crate::files::{Repository, TextFile};

const START: &str = "\
# The standard library

What every program can use, module by module: each public type, effect, trait, and function with \
the comment above it. A function of the module of a type is called on a value, so `text.trim()` \
is `trim` of `std/string` (`[EXP-39]`).

This page is generated from `stdlib/src/` by `cargo xtask codegen`. Do not edit it.
";

/// The public declarations of a module, by kind.
#[derive(Default)]
struct Items {
    /// Each opaque type as a line of the page.
    opaque: Vec<String>,
    /// Types, effects, and traits as code.
    declarations: Vec<String>,
    /// Functions as code, without `pub` and without what they do.
    functions: Vec<String>,
}

/// The whole page.
pub(super) fn page(repository: &Repository) -> Result<String> {
    let mut out = String::from(START);
    let mut files = repository.files("stdlib/src", "ast")?;
    // The prelude comes first, because every program has it.
    files.sort_by_key(|file| !file.path.ends_with("/prelude.ast"));
    for TextFile { path, text } in files {
        let name = path.rsplit('/').next().unwrap_or(&path);
        let name = name.strip_suffix(".ast").unwrap_or(name);
        let items = items(&text);
        if name == "prelude" {
            out.push_str("\n## The prelude: what needs no import\n");
        } else {
            write!(out, "\n## `std/{name}`\n")?;
        }
        if let Some(about) = about(&text) {
            writeln!(out, "{about}")?;
        }
        if !items.opaque.is_empty() {
            write!(out, "\n{}\n", items.opaque.join("\n"))?;
        }
        for code in [items.declarations, items.functions] {
            if !code.is_empty() {
                write!(out, "\n```ml\n{}\n```\n", code.join("\n\n"))?;
            }
        }
    }
    Ok(out)
}

/// What the comment at the top of a module says about the module. A `///` comment there is about
/// the module only if an empty line follows it.
fn about(text: &str) -> Option<String> {
    let comment = |line: &&str| line.starts_with("//!") || line.starts_with("///");
    let lines: Vec<&str> = text.lines().take_while(comment).collect();
    let after = text.lines().nth(lines.len()).unwrap_or_default();
    let first = lines.first()?;
    if first.starts_with("///") && !after.trim().is_empty() {
        return None;
    }
    let words = lines
        .iter()
        .map(|line| line.get(3..).unwrap_or_default().trim());
    Some(words.collect::<Vec<_>>().join(" "))
}

/// The public declarations of a module, each with its comment and without its code.
fn items(text: &str) -> Items {
    let parsed = asterion_syntax::parse(text);
    let is_public = |node: &SyntaxNode| {
        let mut children = node.children();
        children.any(|child| {
            child.kind() == SyntaxKind::Visibility
                && !asterion_syntax::child_tokens(&child)
                    .any(|token| token.kind() == SyntaxKind::LParen)
        })
    };
    let mut items = Items::default();
    for node in parsed.syntax().children().filter(is_public) {
        let Some(shown) = shown(&node, text) else {
            continue;
        };
        let comment = comment(&node, text);
        if node.kind() == SyntaxKind::Fn {
            let signature = shown.strip_prefix("pub ").unwrap_or(shown);
            items.functions.push(format!("{comment}{signature}"));
        } else if is_opaque(&node) {
            let name = shown.rsplit(' ').next().unwrap_or(shown);
            let words = comment.replace("/// ", "").replace("///", "");
            let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
            items
                .opaque
                .push(format!("- `{name}`, an opaque type. {words}"));
        } else {
            items.declarations.push(format!("{comment}{shown}"));
        }
    }
    items
}

/// The text of a declaration up to where its code begins, without the comment at its start.
fn shown<'text>(node: &SyntaxNode, text: &'text str) -> Option<&'text str> {
    let start = usize::from(node.text_range().start());
    let whole = text.get(start..cut(node)?)?;
    let comment = comment(node, text);
    Some(whole.get(comment.len()..)?.trim())
}

/// The `///` lines at the start of a declaration, each with its line end.
fn comment<'text>(node: &SyntaxNode, text: &'text str) -> &'text str {
    let start = usize::from(node.text_range().start());
    let whole = text.get(start..).unwrap_or_default();
    let is_comment = |line: &&str| line.trim_start().starts_with("///");
    let lines = whole.split_inclusive('\n').take_while(is_comment);
    let length: usize = lines.map(str::len).sum();
    whole.get(..length).unwrap_or_default()
}

fn is_opaque(node: &SyntaxNode) -> bool {
    asterion_syntax::child_tokens(node).any(|token| token.kind() == SyntaxKind::OpaqueKw)
}

/// Where the part of a declaration that is shown ends. A function ends before its code, and an
/// opaque type before what it is made of. Other kinds of declarations are not shown.
fn cut(node: &SyntaxNode) -> Option<usize> {
    let end = usize::from(node.text_range().end());
    let before = |kind: SyntaxKind| {
        let child = node.children().find(|child| child.kind() == kind);
        child.map(|child| usize::from(child.text_range().start()))
    };
    let token =
        |kind: SyntaxKind| asterion_syntax::child_tokens(node).find(|token| token.kind() == kind);
    let kind = node.kind();
    if kind == SyntaxKind::Fn {
        Some(before(SyntaxKind::Block).unwrap_or(end))
    } else if kind == SyntaxKind::TypeDecl && is_opaque(node) {
        Some(usize::from(token(SyntaxKind::Eq)?.text_range().start()))
    } else {
        let is_whole = [SyntaxKind::TypeDecl, SyntaxKind::Effect, SyntaxKind::Trait];
        is_whole.contains(&kind).then_some(end)
    }
}

#[cfg(test)]
mod tests {
    use super::{about, items};

    #[test]
    fn a_function_is_shown_without_its_code() {
        let text = "/// Adds one.\npub fn next(number: i32) -> i32 { number + 1 }\n\n\
                    /// Package helper.\npub(pkg) fn inside() -> i32 { 1 }\n\n\
                    fn hidden() -> i32 { 1 }\n";
        let expected = ["/// Adds one.\nfn next(number: i32) -> i32"];
        assert_eq!(items(text).functions, expected);
    }

    #[test]
    fn an_opaque_type_is_shown_without_what_it_is_made_of() {
        let text = "//! Time.\n\n/// A moment.\npub opaque type Time = i64\n  deriving (Eq)\n\n\
                    /// A day.\npub type Day = | Day(i32)\n";
        let found = items(text);
        assert_eq!(found.opaque, ["- `Time`, an opaque type. A moment."]);
        assert_eq!(
            found.declarations,
            ["/// A day.\npub type Day = | Day(i32)"]
        );
        assert_eq!(about(text).as_deref(), Some("Time."));
    }

    #[test]
    fn a_comment_directly_above_a_declaration_is_not_about_the_module() {
        assert_eq!(about("/// Adds one.\npub fn next() -> i32 { 1 }\n"), None);
        let about_module = about("/// Lists.\n\npub fn next() -> i32 { 1 }\n");
        assert_eq!(about_module.as_deref(), Some("Lists."));
    }
}
