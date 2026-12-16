//! Formats a whole file, and checks that nothing was lost.

use asterion_syntax::{SyntaxElement, SyntaxError, SyntaxKind, SyntaxNode};

use crate::{doc, rules};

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
