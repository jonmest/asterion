//! Places in a program that stay the same when text around them changes (PAT-01, PAT-12).

use crate::{FileId, Symbol};

/// A top-level declaration, identified by its name rather than its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemId {
    /// The file that contains the declaration.
    pub file: FileId,
    /// Its name. For an `impl`, the text of its header, such as `Show for Order`.
    pub name: Symbol,
    /// How many declarations with the same name come before it. Zero in a correct program.
    pub earlier_duplicates: u32,
}

/// A node within a declaration. Numbering starts again in each one, so that editing a declaration
/// never renumbers another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(u32);

impl NodeId {
    /// The declaration itself.
    pub const ROOT: Self = Self(0);

    /// The number that follows this one, or `None` after 2^32 nodes.
    pub fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }

    /// The number that is this many numbers later, or `None` after 2^32 nodes.
    #[must_use]
    pub fn after(self, count: usize) -> Option<Self> {
        self.0.checked_add(u32::try_from(count).ok()?).map(Self)
    }

    /// Its place in a list with one entry for each node.
    #[must_use]
    pub fn position(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }
}

/// A node somewhere in the program. Drivers look up its current position when they need it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Anchor {
    /// The declaration that contains the node.
    pub item: ItemId,
    /// The node.
    pub node: NodeId,
}

#[cfg(test)]
mod tests {
    use super::NodeId;

    #[test]
    fn nodes_are_numbered_in_order() {
        let second = NodeId::ROOT.next().unwrap();
        assert!(NodeId::ROOT < second);
        assert_eq!(second.after(3), Some(NodeId(4)));
        assert_eq!(NodeId(u32::MAX).next(), None);
        assert_eq!(second.after(usize::MAX), None);
    }
}
