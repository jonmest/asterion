//! Functions of traits and implementations (TYP-19).

use asterion_resolve::Enclosing;

use crate::checker;
use crate::context::{Context, Implemented};
use crate::types::ty::Types;
use crate::types::written;
use crate::types::written::{Source, Written};

/// Whether there is a mistake in the type of the implementation around a function. Its functions
/// mention that type again, and the mistake should be reported once.
pub(crate) fn is_in_broken_implementation(enclosing: Enclosing, context: &Context<'_>) -> bool {
    let Some(Implemented {
        signature,
        implementation,
        ..
    }) = context.implementation(enclosing.item)
    else {
        return false;
    };
    if written::has_row_parameters(signature) {
        return true;
    }
    let mut types = Types::default();
    let arguments = checker::own_parameters(signature, &mut types);
    let source = Source::new(&signature.types, &arguments);
    let target = Written::silent(*context, enclosing.item, &mut types, |written| {
        written.ty(implementation.target, source)
    });
    types.has_error(target)
}
