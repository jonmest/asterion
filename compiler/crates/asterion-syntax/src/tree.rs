//! The lossless syntax tree (ARC-05).

use crate::SyntaxKind;
use crate::ast::{AstNode, Item};

/// Connects `rowan`, which knows nothing about Asterion, with [`SyntaxKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Asterion {}

impl rowan::Language for Asterion {
    type Kind = SyntaxKind;

    fn kind_from_raw(raw: rowan::SyntaxKind) -> SyntaxKind {
        SyntaxKind::from_number(raw.0)
    }

    fn kind_to_raw(kind: SyntaxKind) -> rowan::SyntaxKind {
        rowan::SyntaxKind(kind.number())
    }
}

/// A node of the syntax tree, with access to its parent and siblings.
pub type SyntaxNode = rowan::SyntaxNode<Asterion>;
/// A token of the syntax tree. Comments and whitespace are tokens too.
pub type SyntaxToken = rowan::SyntaxToken<Asterion>;
/// A node or a token.
pub type SyntaxElement = rowan::SyntaxElement<Asterion>;

/// The direct child tokens of `node`, including trivia.
pub fn child_tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    node.children_with_tokens()
        .filter_map(SyntaxElement::into_token)
}

/// Every token inside `node` in source order, including trivia.
pub fn descendant_tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    node.descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
}

/// Whether the parser found where the code in `node` ends, and no declaration that goes elsewhere.
/// Otherwise what the code means is only a guess, and the parser has said what is wrong (ARC-02).
#[must_use]
pub fn is_whole(node: &SyntaxNode) -> bool {
    node.descendants().all(|node| {
        let has = |kind| child_tokens(&node).any(|token| token.kind() == kind);
        let is_open = has(SyntaxKind::LBrace) && !has(SyntaxKind::RBrace);
        let is_declaration =
            |child: SyntaxNode| child.kind() == SyntaxKind::Import || Item::cast(child).is_some();
        let is_misplaced = node.kind() == SyntaxKind::Error && node.children().any(is_declaration);
        !is_open && !is_misplaced
    })
}

/// The doc comment directly before a declaration, a field, or a variant, which the parser puts into
/// its node. Without `///` and the lines with a word of their own, and empty if there is none.
#[must_use]
pub fn documentation(node: &SyntaxNode) -> String {
    let is_text = |line: &String| {
        let words = [ALSO, HANDLERS];
        words.iter().all(|word| names_after(word, line).is_empty())
    };
    let lines = comment_lines(node).filter(is_text);
    lines.collect::<Vec<_>>().join("\n")
}

/// Begins the line `/// also: drop, slice_from`.
const ALSO: &str = "also: ";

/// Begins the line `/// handlers: View`.
const HANDLERS: &str = "handlers: ";

/// The names in the line `/// also: drop, slice_from` of the comment before a declaration, a variant,
/// or an operation (MOD-32).
#[must_use]
pub fn other_names(node: &SyntaxNode) -> Vec<String> {
    names_in_comment(node, ALSO)
}

/// The effects in the line `/// handlers: View` of the comment before a declaration: only a handler of one of
/// them needs it (CMD-06).
#[must_use]
pub fn handlers(node: &SyntaxNode) -> Vec<String> {
    names_in_comment(node, HANDLERS)
}

fn names_in_comment(node: &SyntaxNode, word: &str) -> Vec<String> {
    let names = comment_lines(node).map(|line| {
        let names = names_after(word, &line).into_iter();
        names.map(str::to_owned).collect::<Vec<_>>()
    });
    names.flatten().collect()
}

/// The lines of the comment before a declaration, without `///`.
fn comment_lines(node: &SyntaxNode) -> impl Iterator<Item = String> + use<> {
    let comments = child_tokens(node).filter(|token| token.kind() == SyntaxKind::DocComment);
    comments.map(|token| {
        let text = token.text().trim_end();
        let text = text.strip_prefix("///").unwrap_or(text);
        text.strip_prefix(' ').unwrap_or(text).to_owned()
    })
}

/// The names in a line such as `also: drop, slice_from`, which begins with `word`. Other lines have none.
fn names_after<'line>(word: &str, line: &'line str) -> Vec<&'line str> {
    let is_name = |name: &&str| {
        let is_letter = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
        !name.is_empty() && name.chars().all(is_letter)
    };
    let names = line.strip_prefix(word).map(|names| names.split(", "));
    let names: Vec<_> = names.into_iter().flatten().collect();
    if names.iter().all(is_name) {
        names
    } else {
        Vec::new()
    }
}
