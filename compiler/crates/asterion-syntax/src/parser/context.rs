//! What the surrounding code means for an expression.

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

/// What the surrounding code means for an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Context {
    pub(crate) line_breaks: LineBreaks,
    pub(crate) braces: Braces,
    /// Whether an `else` after the expression belongs to a `let` whose pattern may not fit
    /// (EXP-53).
    pub(crate) has_let_else: bool,
}

impl Context {
    /// Inside `{ }` with statements.
    pub(crate) const BLOCK: Self = Self {
        line_breaks: LineBreaks::EndStatements,
        braces: Braces::Allowed,
        has_let_else: false,
    };
    /// Inside brackets whose contents are separated by commas.
    pub(crate) const BRACKETS: Self = Self {
        line_breaks: LineBreaks::Ignored,
        braces: Braces::Allowed,
        has_let_else: false,
    };
}
