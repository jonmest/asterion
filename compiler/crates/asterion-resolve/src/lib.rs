//! Finds out what every name in a program refers to.

mod cycles;
mod item_tree;
mod module_scope;
mod names;
mod source_map;
mod suggest;
mod unused;

pub use cycles::import_cycles;
pub use item_tree::{
    Abstraction, Import, ImportedName, Item, ItemKind, ItemTree, TypeShape, Visibility, item_tree,
};
pub use module_scope::{ModuleScope, module_scope};
pub use names::{Constructor, Definition, Modules, Names, Primitive, Program};
pub use source_map::{Declaration, SourceMap, declarations};
pub use unused::unused_imports;
