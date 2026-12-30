//! What the editor shows about checked code without asking the compiler again.

use asterion_span::TextSize;

pub(crate) mod candidate;
mod checks;
mod deriving;
pub(crate) mod importing;
pub(crate) mod imports;
pub(crate) mod inlay;
pub(crate) mod named_fields;
pub(crate) mod names;
pub(crate) mod outside;
pub(crate) mod rename;
pub(crate) mod tokens;

/// A type or effect that the code does not say, shown after code for `textDocument/inlayHint`.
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
    /// The effects that a `with` handles.
    Handled,
}
