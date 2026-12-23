//! What the surrounding code means for an expression.

use std::mem;

use super::Parser;
use crate::SyntaxKind;
use crate::kind::TokenSet;

/// Whether a line break ends a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineBreaks {
    /// In blocks.
    EndStatements,
    /// In parentheses and other brackets.
    Ignored,
}

/// Whether a `{` after an expression belongs to it: in `Order { ... }`, which creates a record, or
/// in `run(x) { ... }`, a block after a call (EXP-50).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Braces {
    Allowed,
    /// In `if x {`, the brace starts the block (GRM-13).
    Forbidden,
}

/// What belongs to the code around an expression, if it follows the expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Next {
    /// Nothing that could also belong to the expression.
    Unknown,
    /// The `else` of a `let` whose pattern may not fit (EXP-53).
    LetElse,
    /// The `&&` before another condition, after the value of an `if let` (EXP-46).
    Condition,
}

/// What the surrounding code means for an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Context {
    pub(crate) line_breaks: LineBreaks,
    pub(crate) braces: Braces,
    pub(crate) next: Next,
}

impl Context {
    /// Inside `{ }` with statements.
    pub(crate) const BLOCK: Self = Self {
        line_breaks: LineBreaks::EndStatements,
        braces: Braces::Allowed,
        next: Next::Unknown,
    };
    /// Inside brackets whose contents are separated by commas.
    pub(crate) const BRACKETS: Self = Self {
        line_breaks: LineBreaks::Ignored,
        braces: Braces::Allowed,
        next: Next::Unknown,
    };
}

impl Parser<'_> {
    /// Runs `parse` with other rules for line breaks and braces.
    pub(crate) fn within<T>(&mut self, context: Context, parse: impl FnOnce(&mut Self) -> T) -> T {
        let outer = mem::replace(&mut self.context, context);
        let result = parse(self);
        self.context = outer;
        result
    }

    /// Runs `parse` for an expression that is followed by a block.
    pub(crate) fn in_header<T>(&mut self, parse: impl FnOnce(&mut Self) -> T) -> T {
        let context = Context {
            braces: Braces::Forbidden,
            next: Next::Unknown,
            ..self.context
        };
        self.within(context, parse)
    }

    /// Runs `parse` for a condition in a header that `&&` ends.
    pub(crate) fn before_next_condition<T>(&mut self, parse: impl FnOnce(&mut Self) -> T) -> T {
        let context = Context {
            braces: Braces::Forbidden,
            next: Next::Condition,
            ..self.context
        };
        self.within(context, parse)
    }

    /// Whether another condition follows the one that is read here.
    pub(crate) fn at_next_condition(&self) -> bool {
        self.context.next == Next::Condition
            && self.at_operator(TokenSet::new(&[SyntaxKind::AmpAmp]))
    }

    pub(crate) fn has_let_else(&self) -> bool {
        self.context.next == Next::LetElse
    }

    /// Runs `parse` for the value of a `let` whose pattern may not fit.
    pub(crate) fn before_let_else<T>(&mut self, parse: impl FnOnce(&mut Self) -> T) -> T {
        let context = Context {
            next: Next::LetElse,
            ..self.context
        };
        self.within(context, parse)
    }
}
