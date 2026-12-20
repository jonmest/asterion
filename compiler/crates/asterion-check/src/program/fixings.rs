//! The types that the bounds of a declaration fix, as in `R: Runner[Action = fn() -> i32]`
//! (TYP-34).

use asterion_resolve::Signature;
use asterion_span::{ItemId, Symbol};

use crate::checker;
use crate::context::Context;
use crate::traits::bounds;
use crate::types::ty::{TyId, Types};
use crate::types::written::{Source, Written};

/// A type that a bound fixes.
#[derive(Debug, Clone, Copy)]
pub struct Fixing {
    /// The type parameter that has the bound.
    pub of: TyId,
    /// The trait that has the type.
    pub by: ItemId,
    /// The name of the type.
    pub name: Symbol,
    /// What it is.
    pub ty: TyId,
}

/// All types that the bounds of a declaration fix, as seen from its own code.
#[derive(Debug)]
pub struct Fixings {
    /// All types in them.
    pub types: Types,
    /// The types, in the order in which the bounds are written.
    pub all: Vec<Fixing>,
}

/// The types that the bounds of the type parameters of a declaration fix.
#[must_use]
pub fn fixings(item: ItemId, signature: &Signature, context: &Context<'_>) -> Fixings {
    let mut types = Types::default();
    let arguments = checker::own_parameters(item, signature, context, &mut types);
    let source = Source::new(signature, &arguments);
    let mut all = Vec::new();
    for (generic, of) in signature.generics.iter().zip(&arguments) {
        for fixed in bounds::fixed(&generic.bounds, context) {
            let ty = Written::silent(*context, item, &mut types, |written| {
                written.ty(fixed.ty, source)
            });
            all.push(Fixing {
                of: *of,
                by: fixed.by,
                name: fixed.name,
                ty,
            });
        }
    }
    Fixings { types, all }
}
