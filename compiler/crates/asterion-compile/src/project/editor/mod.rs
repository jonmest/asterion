//! What the editor shows about checked code without asking the compiler again.

use asterion_span::TextSize;

mod aliases;
mod checks;
pub(crate) mod inlay;
pub(crate) mod rename;
mod special;
mod uses;

/// A type or effect that was not written, shown after code for `textDocument/inlayHint`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inlay {
    /// Where it is shown.
    pub offset: TextSize,
    /// What it says.
    pub label: String,
    /// What it shows.
    pub kind: InlayKind,
}

/// What an [`Inlay`] shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlayKind {
    /// The type of a `let` without one written.
    Type,
    /// The effects of a function without `does`.
    Effects,
}
