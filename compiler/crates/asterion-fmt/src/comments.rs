//! Finding comments and line breaks in the original code.
//!
//! Comments are kept where people usually write them: between the elements of a list, such as
//! statements or arguments, and between the parts of a chain. A node with a comment anywhere else is
//! left exactly as it was written, because any other place could change what the comment is about.

use std::iter;

use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};

use crate::doc::Doc;

/// An element of a list, or a comment between elements.
pub(crate) struct Entry {
    pub(crate) content: Content,
    /// Comments after it on the same line.
    pub(crate) trailing: Vec<Doc>,
    pub(crate) blank_before: bool,
}

pub(crate) enum Content {
    Element(SyntaxNode),
    Comment(String),
}

/// Collects the elements and comments among `children`. Other tokens are separators.
pub(crate) fn entries(children: impl Iterator<Item = SyntaxElement>) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut line_breaks = 0;
    let mut blank = false;
    let mut consecutive_breaks = 0;
    for child in children {
        let content = match child {
            SyntaxElement::Node(node) => Content::Element(node),
            SyntaxElement::Token(token) if token.kind().is_comment() => {
                Content::Comment(token.text().trim_end().to_owned())
            }
            SyntaxElement::Token(token) => {
                let breaks = count_line_breaks(&token);
                line_breaks += breaks;
                if token.kind() == SyntaxKind::Whitespace {
                    consecutive_breaks += breaks;
                    blank |= consecutive_breaks > 1;
                } else {
                    consecutive_breaks = 0;
                }
                continue;
            }
        };
        match (entries.last_mut(), content) {
            (Some(previous), Content::Comment(text)) if line_breaks == 0 => {
                previous.trailing.push(Doc::LineSuffix(text));
            }
            (previous, content) => {
                let blank_before = previous.is_some() && blank;
                entries.push(Entry {
                    content,
                    trailing: Vec::new(),
                    blank_before,
                });
            }
        }
        line_breaks = 0;
        blank = false;
        consecutive_breaks = 0;
    }
    entries
}

fn count_line_breaks(token: &SyntaxToken) -> usize {
    token.text().matches('\n').count()
}

/// Whether the first thing after `bracket` is a line break.
pub(crate) fn breaks_after(bracket: &SyntaxToken) -> bool {
    let next = bracket.next_token();
    next.is_some_and(|next| next.kind() == SyntaxKind::Whitespace && count_line_breaks(&next) > 0)
}

/// Whether there is a line break between `token` and the code before it.
pub(crate) fn breaks_before(token: &SyntaxToken) -> bool {
    let before = iter::successors(token.prev_token(), SyntaxToken::prev_token);
    before
        .take_while(|token| token.kind().is_trivia())
        .any(|token| count_line_breaks(&token) > 0)
}

/// The comments that are directly in `node`, without doc comments.
pub(crate) fn direct_comments(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    let tokens = asterion_syntax::child_tokens(node);
    tokens.filter(|token| {
        matches!(
            token.kind(),
            SyntaxKind::LineComment | SyntaxKind::BlockComment
        )
    })
}

/// Comments between two parts of a chain.
#[derive(Debug, Default)]
pub(crate) struct Between {
    /// Those at the end of the line of the first part.
    pub(crate) trailing: Vec<Doc>,
    /// Those on lines of their own, each with its line break.
    pub(crate) leading: Vec<Doc>,
}

/// The comments directly before `token`. Returns `None` if `node` has others as well.
pub(crate) fn comments_before(node: &SyntaxNode, token: &SyntaxToken) -> Option<Between> {
    let mut between = Between::default();
    for comment in direct_comments(node) {
        if comment.text_range().end() > token.text_range().start() {
            return None;
        }
        let text = comment.text().trim_end();
        if between.leading.is_empty() && !breaks_before(&comment) {
            between.trailing.push(Doc::LineSuffix(text.to_owned()));
        } else {
            between.leading.extend([Doc::text(text), Doc::HardLine]);
        }
    }
    Some(between)
}

/// The code exactly as it was written.
pub(crate) fn verbatim(node: &SyntaxNode) -> Doc {
    Doc::text(node.text().to_string())
}
