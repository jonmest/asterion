//! Formats a whole file, and checks that nothing was lost.

use std::iter;

use asterion_syntax::{SyntaxElement, SyntaxError, SyntaxKind, SyntaxNode, SyntaxToken};

use crate::{print, rules, spacing};

/// The length that lines should not exceed.
const WIDTH: usize = 100;

/// Why code was not formatted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    /// It has syntax errors.
    Syntax(Vec<SyntaxError>),
    /// Formatting would have changed its meaning or lost a comment. This is a bug in the formatter.
    WouldChangeCode,
}

/// Formats a whole file.
///
/// # Errors
/// If the code has syntax errors.
pub fn format(text: &str) -> Result<String, FormatError> {
    let parsed = asterion_syntax::parse(text);
    if !parsed.errors().is_empty() {
        return Err(FormatError::Syntax(parsed.errors().to_vec()));
    }
    let formatted = print::print(&rules::file(&parsed.syntax()), WIDTH);
    let again = asterion_syntax::parse(&formatted);
    if again.errors().is_empty() && content(&again.syntax()) == content(&parsed.syntax()) {
        Ok(spacing::separate(&again.syntax(), &formatted))
    } else {
        Err(FormatError::WouldChangeCode)
    }
}

/// Whether this is the `|` before the first of several variants, which is there or not
/// depending on the lines (GRM-05).
fn is_first_bar(token: &SyntaxToken) -> bool {
    let is_variant = |node: &SyntaxNode| node.kind() == SyntaxKind::Variant;
    let variant = token.parent().filter(is_variant);
    let Some(variant) = variant.filter(|_| token.kind() == SyntaxKind::Pipe) else {
        return false;
    };
    let is_first = !variant
        .prev_sibling()
        .is_some_and(|before| is_variant(&before));
    let has_more = variant
        .next_sibling()
        .is_some_and(|after| is_variant(&after));
    is_first && has_more
}

/// Whether this is a part of `= { ... }` in a function that formatting leaves out: the `=`, and the
/// block without braces and the statement around the block that the parser makes for it (EXP-26).
fn is_needless(element: &SyntaxElement) -> bool {
    let block = match element {
        SyntaxElement::Token(token) if token.kind() == SyntaxKind::Eq => {
            let function = token.parent();
            let function = function.filter(|parent| parent.kind() == SyntaxKind::Fn);
            function.and_then(|function| {
                function
                    .children()
                    .find(|child| child.kind() == SyntaxKind::Block)
            })
        }
        SyntaxElement::Token(_) => None,
        SyntaxElement::Node(node) if node.kind() == SyntaxKind::ExprStmt => node.parent(),
        SyntaxElement::Node(node) => Some(node.clone()),
    };
    let value = block.as_ref().and_then(rules::expression_body);
    value.is_some_and(|value| value.kind() == SyntaxKind::Block)
}

/// Everything that formatting has to preserve: the structure, the tokens other than separators, and
/// the comments. The order of the imports, and that of the names in one, is none of it, unless they
/// pass on names (MOD-33).
fn content(root: &SyntaxNode) -> Vec<Vec<(SyntaxKind, String)>> {
    let is_import = |child: &SyntaxElement| {
        let node = child.as_node();
        node.is_some_and(|node| node.kind() == SyntaxKind::Import && !rules::keeps_order(node))
    };
    let (imports, others): (Vec<_>, Vec<_>) = root.children_with_tokens().partition(is_import);
    let imports = imports.iter().filter_map(SyntaxElement::as_node);
    let mut parts: Vec<_> = imports.map(import).collect();
    parts.sort();
    parts.extend(others.into_iter().map(|child| match child {
        SyntaxElement::Node(node) => elements(node.descendants_with_tokens()),
        token @ SyntaxElement::Token(_) => elements(iter::once(token)),
    }));
    parts.retain(|part| !part.is_empty());
    parts
}

fn import(import: &SyntaxNode) -> Vec<(SyntaxKind, String)> {
    let is_name = |element: &SyntaxElement| {
        let mut nodes = element.ancestors();
        nodes.any(|node| node.kind() == SyntaxKind::ImportName)
    };
    let (names, mut rest): (Vec<_>, Vec<_>) = import.descendants_with_tokens().partition(is_name);
    let mut names = elements(names.into_iter());
    names.sort();
    let mut rest = elements(rest.drain(..));
    rest.append(&mut names);
    rest
}

fn elements(elements: impl Iterator<Item = SyntaxElement>) -> Vec<(SyntaxKind, String)> {
    let elements = elements
        .filter(|element| !is_needless(element))
        .filter_map(|element| match element {
            SyntaxElement::Node(node) => Some((node.kind(), String::new())),
            SyntaxElement::Token(token) => {
                let is_layout = matches!(
                    token.kind(),
                    SyntaxKind::Whitespace
                        | SyntaxKind::ByteOrderMark
                        | SyntaxKind::Comma
                        | SyntaxKind::Semicolon
                );
                let is_kept = !is_layout && !is_first_bar(&token);
                is_kept.then(|| (token.kind(), token.text().trim_end().to_owned()))
            }
        });
    elements.collect()
}
