//! The names that machine code uses for the places of the image, which the image resolves.

use asterion_mir::{FunctionId, StaticId};
use cranelift_codegen::ir::UserExternalName;

/// A place in the image that code refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Symbol {
    /// The code of a function.
    Function(FunctionId),
    /// A static object.
    Static(StaticId),
    /// The table of the functions of the runtime library.
    Table,
    /// The words of the values outside of functions.
    Globals,
}

const FUNCTIONS: u32 = 0;
const STATICS: u32 = 1;
const AREAS: u32 = 2;

impl Symbol {
    /// The name that Cranelift keeps for it.
    pub(crate) fn name(self) -> UserExternalName {
        let (namespace, index) = match self {
            Symbol::Function(FunctionId(index)) => (FUNCTIONS, index),
            Symbol::Static(StaticId(index)) => (STATICS, index),
            Symbol::Table => (AREAS, 0),
            Symbol::Globals => (AREAS, 1),
        };
        UserExternalName { namespace, index }
    }

    /// The symbol with this name.
    pub(crate) fn from_name(name: &UserExternalName) -> Option<Symbol> {
        match (name.namespace, name.index) {
            (FUNCTIONS, index) => Some(Symbol::Function(FunctionId(index))),
            (STATICS, index) => Some(Symbol::Static(StaticId(index))),
            (AREAS, 0) => Some(Symbol::Table),
            (AREAS, 1) => Some(Symbol::Globals),
            _ => None,
        }
    }
}
