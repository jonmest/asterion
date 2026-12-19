//! What the parser writes down instead of building a tree (PAT-05).

use super::Parser;
use crate::SyntaxKind;

/// A step in building the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Event {
    /// Starts a node. The kind is missing while the node is not complete, and stays missing if it
    /// is given up. `parent` is the later event that starts a node around this one.
    Start {
        kind: Option<SyntaxKind>,
        parent: Option<usize>,
    },
    /// Ends the innermost node.
    Finish,
    /// Adds the next token.
    Token,
    /// Adds the next token as another kind, for recovery after a mistake.
    TokenAs(SyntaxKind),
}

/// The start of a node. Without a call to [`Marker::complete`], there is no node.
#[must_use]
pub(crate) struct Marker(usize);

/// A finished node, which can still get a parent.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Completed(usize);

impl Marker {
    pub(crate) fn complete(self, p: &mut Parser<'_>, node: SyntaxKind) -> Completed {
        if let Some(Event::Start { kind, .. }) = p.events.get_mut(self.0) {
            *kind = Some(node);
        }
        p.events.push(Event::Finish);
        Completed(self.0)
    }
}

impl Completed {
    /// Starts a node that contains this one.
    pub(crate) fn precede(self, p: &mut Parser<'_>) -> Marker {
        let outer = p.start();
        if let Some(Event::Start { parent, .. }) = p.events.get_mut(self.0) {
            *parent = Some(outer.0);
        }
        outer
    }
}

impl Parser<'_> {
    pub(crate) fn start(&mut self) -> Marker {
        self.events.push(Event::Start {
            kind: None,
            parent: None,
        });
        Marker(self.events.len() - 1)
    }
}
