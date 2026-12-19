//! Where declarations are written, and how they look, for the language server.

use asterion_resolve::PackageId;
use asterion_span::{ItemId, Span, TextRange};
use asterion_syntax::ast::AstNode;
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::files::{self, File};

/// How many lines of a declaration other than a function are shown at most.
const LINES: usize = 20;

/// A declaration that code refers to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Referred {
    /// Where its name is written. `None` in the standard library, whose files the compiler brings
    /// along and which have no place on the disk.
    pub place: Option<Span>,
    /// The declaration as it is written: for a function the line up to its code, such as
    /// `pub fn view(model: Model) -> Unit does Page[Msg]`.
    pub header: String,
    /// Its doc comment, without the `///`.
    pub doc: String,
}

/// What `name` names in `file`: the declaration `item`, or the variant, field, or operation of it
/// with the name `member`.
pub(crate) fn referred(file: &File, item: ItemId, member: Option<&str>) -> Option<Referred> {
    let declaration = file.declarations.iter().find(|found| found.id == item)?;
    let node = declaration.syntax.syntax();
    let node = match member {
        Some(member) => member_node(node, member)?,
        None => node.clone(),
    };
    let name = name_token(&node).map_or_else(|| trimmed(&node), |token| token.text_range());
    // What `deriving (Remote)` wrote is not in the file, and is found at `Remote` (PRG-20).
    let name = declaration.written_at().unwrap_or(name);
    let place = (file.package != PackageId::LIBRARY).then_some(Span {
        file: file.id,
        range: name,
    });
    Some(Referred {
        place,
        header: header(&node),
        doc: doc(&node),
    })
}

/// The variant, field, or operation called `name` inside a declaration.
fn member_node(node: &SyntaxNode, name: &str) -> Option<SyntaxNode> {
    let members = node.descendants().filter(|child| {
        matches!(
            child.kind(),
            SyntaxKind::Variant | SyntaxKind::Field | SyntaxKind::Fn
        )
    });
    let mut members =
        members.filter(|child| name_token(child).is_some_and(|token| token.text() == name));
    members.next()
}

/// The name of a declaration: its first name that is not inside another node.
pub(crate) fn name_token(node: &SyntaxNode) -> Option<SyntaxToken> {
    let mut tokens = asterion_syntax::child_tokens(node);
    tokens.find(|token| {
        matches!(
            token.kind(),
            SyntaxKind::LowerIdent | SyntaxKind::UpperIdent
        )
    })
}

/// The range of a node without comments and spaces around it.
pub(crate) fn trimmed(node: &SyntaxNode) -> TextRange {
    let mut tokens = code_tokens(node);
    let Some(first) = tokens.next() else {
        return TextRange::empty(node.text_range().start());
    };
    let end = tokens
        .last()
        .unwrap_or_else(|| first.clone())
        .text_range()
        .end();
    TextRange::new(first.text_range().start(), end)
}

/// The tokens of a node that are code, not comments or spaces.
fn code_tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    asterion_syntax::descendant_tokens(node).filter(|token| !token.kind().is_trivia())
}

/// The doc comment directly before a declaration, which the parser puts into its node.
pub(crate) fn doc(node: &SyntaxNode) -> String {
    let tokens = asterion_syntax::child_tokens(node);
    let comments = tokens.filter(|token| token.kind() == SyntaxKind::DocComment);
    let lines = comments.map(|token| {
        let text = token.text().trim_end();
        let text = text.strip_prefix("///").unwrap_or(text);
        text.strip_prefix(' ').unwrap_or(text).to_owned()
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// A declaration as it is written, without comments. A function ends before its code and is
/// written on one line; anything else is shown with at most `LINES` lines.
pub(crate) fn header(node: &SyntaxNode) -> String {
    let body = node
        .children()
        .find(|child| child.kind() == SyntaxKind::Block);
    let end = body.map(|body| body.text_range().start());
    let mut text = String::new();
    let mut started = false;
    for token in asterion_syntax::descendant_tokens(node) {
        if end.is_some_and(|end| token.text_range().start() >= end) {
            break;
        }
        let kind = token.kind();
        let is_comment = kind.is_trivia() && kind != SyntaxKind::Whitespace;
        // The `|` before a variant is not part of it.
        started |= !kind.is_trivia() && kind != SyntaxKind::Pipe;
        if started && !is_comment {
            text.push_str(token.text());
        }
    }
    if end.is_some() {
        return files::one_line(&text);
    }
    let lines = text
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty());
    let mut lines: Vec<&str> = lines.collect();
    if lines.len() > LINES {
        lines.truncate(LINES);
        lines.push("...");
    }
    lines.join("\n")
}
