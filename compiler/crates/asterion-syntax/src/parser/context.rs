//! What the surrounding code means for an expression.

/// Whether a line break ends a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineBreaks {
    /// In blocks.
    EndStatements,
    /// In parentheses and other brackets.
    Ignored,
}

/// Whether `Order { ... }` creates a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Records {
    Allowed,
    /// In `if x {`, the brace starts the block (GRM-13).
    Forbidden,
}

/// What the surrounding code means for an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Context {
    pub(crate) line_breaks: LineBreaks,
    pub(crate) records: Records,
}

impl Context {
    /// Inside `{ }` with statements.
    pub(crate) const BLOCK: Self = Self {
        line_breaks: LineBreaks::EndStatements,
        records: Records::Allowed,
    };
    /// Inside brackets whose contents are separated by commas.
    pub(crate) const BRACKETS: Self = Self {
        line_breaks: LineBreaks::Ignored,
        records: Records::Allowed,
    };
}
