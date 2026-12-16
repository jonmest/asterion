//! Where diagnostics are in the files.

use asterion_diag::Location;
use asterion_span::{Anchor, SourceFiles, Span};

/// What is needed to turn a [`Location`] into a place in a file.
pub struct Sources<'sources> {
    /// The files that diagnostics refer to.
    pub files: &'sources SourceFiles,
    /// Finds the current position of a node.
    pub find_node: &'sources dyn Fn(Anchor) -> Option<Span>,
}

impl Sources<'_> {
    pub(crate) fn span(&self, location: Location) -> Option<Span> {
        match location {
            Location::Text(span) => Some(span),
            Location::Node(anchor) => (self.find_node)(anchor),
        }
    }
}
