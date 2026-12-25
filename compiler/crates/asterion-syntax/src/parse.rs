//! Turns text into a syntax tree.

use asterion_span::{TextRange, TextSize};
use asterion_spec::SpecRule;
use rowan::GreenNode;

use crate::lexer::{self, Lexed};
use crate::{SyntaxError, SyntaxNode, parser};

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
    let Lexed {
        tokens,
        mut errors,
        unclosed,
    } = lexer::lex(text);
    let direction_errors = lexer::direction_errors(text, &tokens);
    let (green, parse_errors) = parser::parse(entry, text, &tokens);
    errors.extend(parse_errors);
    if !unclosed.is_empty() {
        errors.retain(|error| !follows_from_quote(error, &unclosed, text));
    }
    errors.extend(direction_errors);
    errors.sort_by_key(|error| (error.range.start(), error.range.end()));
    Parse { green, errors }
}

/// Whether an error is on a line on which the quote of a string is missing, or about the first code
/// after it. `unclosed` is where quotes are missing, in the order of the text.
fn follows_from_quote(error: &SyntaxError, unclosed: &[TextSize], text: &str) -> bool {
    let start = error.range.start();
    let next = unclosed.partition_point(|quote| *quote < start);
    if let Some(quote) = unclosed.get(next) {
        let is_itself = *quote == start && error.rule == SpecRule::LEX_16;
        let is_on_line = !lexer::slice(text, TextRange::new(start, *quote)).contains('\n');
        if is_itself || is_on_line {
            return !is_itself;
        }
    }
    let last = next.checked_sub(1).and_then(|last| unclosed.get(last));
    last.is_some_and(|quote| {
        let between = lexer::slice(text, TextRange::new(*quote, start));
        let next_line = between.split_once('\n');
        next_line.is_none_or(|(_, code)| code.trim().is_empty())
    })
}
