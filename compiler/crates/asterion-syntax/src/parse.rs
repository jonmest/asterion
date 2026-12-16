//! Turns text into a syntax tree.

use rowan::GreenNode;

use crate::{SyntaxError, SyntaxNode, lexer, parser};

/// What a text is expected to contain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// A whole file.
    File,
    /// Statements and declarations in any order, as in documentation.
    Fragment,
    /// Function signatures without bodies, as in documentation of libraries.
    Signatures,
}

/// A syntax tree and the problems found while building it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parse {
    green: GreenNode,
    errors: Vec<SyntaxError>,
}

impl Parse {
    /// The root of the tree.
    #[must_use]
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone())
    }

    /// The problems, in the order of the text.
    #[must_use]
    pub fn errors(&self) -> &[SyntaxError] {
        &self.errors
    }
}

/// Parses a whole file.
#[must_use]
pub fn parse(text: &str) -> Parse {
    parse_as(Entry::File, text)
}

/// Parses `text` as something other than a file.
#[must_use]
pub fn parse_as(entry: Entry, text: &str) -> Parse {
    let (tokens, mut errors) = lexer::lex(text);
    let (green, parse_errors) = parser::parse(entry, text, &tokens);
    errors.extend(parse_errors);
    errors.sort_by_key(|error| (error.range.start(), error.range.end()));
    Parse { green, errors }
}
