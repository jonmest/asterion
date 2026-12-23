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
