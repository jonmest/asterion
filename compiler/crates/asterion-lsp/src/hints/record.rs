//! What a hint says, and the edit that makes the operation safe.

use asterion_span::TextRange;

/// One hint: where it points, what it says, and how to fix it if that is safe.
pub(crate) struct Hint {
    /// The place that the editor underlines.
    pub(crate) range: TextRange,
    /// What the hint says.
    pub(crate) message: &'static str,
    /// The safe replacement, if there is one.
    pub(crate) fix: Option<Fix>,
}

/// How to replace an operation that can stop the program by its safe function.
pub(crate) enum Fix {
    /// A division or remainder becomes a method call on its left operand.
    Binary {
        /// The whole expression to replace.
        range: TextRange,
        /// The name of the safe function, such as `checked_div`.
        name: &'static str,
        /// The left operand.
        left: Operand,
        /// The right operand.
        right: Operand,
    },
    /// An index becomes a call of `get`.
    Index {
        /// The whole expression to replace.
        range: TextRange,
        /// The array that is indexed.
        array: Operand,
        /// The position in the array.
        position: TextRange,
    },
    /// A call of a library function gets the name of its safe partner.
    Rename {
        /// The name to replace.
        range: TextRange,
        /// The name of the safe function, such as `checked_slice`.
        name: &'static str,
    },
}

/// A part of an expression that is copied into a fix.
pub(crate) struct Operand {
    /// Its place in the text, with any parentheses around it.
    pub(crate) range: TextRange,
    /// Whether the fix puts it in parentheses.
    pub(crate) wrap: Wrap,
}

/// Whether a copied operand gets another pair of parentheses.
pub(crate) enum Wrap {
    /// It is written as it is.
    AsIs,
    /// It is written in parentheses, as `(a + b)`.
    Parentheses,
}
