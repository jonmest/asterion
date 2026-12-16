//! Formats Asterion code in the one official style (ARC-24).
//!
//! Short code stays on one line and long code is split at the outermost brackets first. Three things
//! are kept as they were written: single blank lines, a line break after an opening bracket, and
//! line breaks before `|>`, `.call()`, and `| Variant`.

mod comments;
mod doc;
mod lists;
mod rules;

use asterion_syntax::{SyntaxElement, SyntaxError, SyntaxKind, SyntaxNode};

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
    let formatted = doc::print(&rules::file(&parsed.syntax()), WIDTH);
    let again = asterion_syntax::parse(&formatted);
    if again.errors().is_empty() && content(&again.syntax()) == content(&parsed.syntax()) {
        Ok(formatted)
    } else {
        Err(FormatError::WouldChangeCode)
    }
}

/// Everything that formatting has to preserve: the structure, the tokens other than separators, and
/// the comments.
fn content(root: &SyntaxNode) -> Vec<(SyntaxKind, String)> {
    let elements = root
        .descendants_with_tokens()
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
                (!is_layout).then(|| (token.kind(), token.text().trim_end().to_owned()))
            }
        });
    elements.collect()
}
