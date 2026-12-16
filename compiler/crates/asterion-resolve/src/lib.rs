//! Finds out what every name in a program refers to.

mod item_tree;
mod source_map;

pub use item_tree::{
    Abstraction, Import, ImportedName, Item, ItemKind, ItemTree, TypeShape, Visibility, item_tree,
};
pub use source_map::{Declaration, SourceMap, declarations};
