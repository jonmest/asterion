//! Whether what the checker found out about the standard library alone also holds in a program.
//!
//! The code of the standard library can only name the standard library, so nearly everything the
//! checker finds out about it is the same in every program. Two lookups see more than that:
//!
//! - `value.name()` looks for `name` in all traits that are public, also in those of the program
//!   (EXP-39). A trait of the program with a function that has the name of a function of a trait
//!   of the standard library can so make a call in the standard library unclear.
//! - The search for an implementation looks at all implementations of a trait (TYP-22). Those of
//!   the program come after those of the standard library, and one for a type of the program can
//!   never be one for a type in the standard library. One for another type is an error
//!   (TYP-21), but it is still found.
//!
//! If a program has neither, the standard library is not checked again.

use asterion_resolve::{Implementation, SignatureKind, TypeDefinition, TypeRef};
use asterion_span::{ItemId, Symbol, UnorderedSet};

use crate::project::Resolved;
use crate::project::checking::Known;

/// Whether what the checker found out about the standard library alone holds in a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reuse {
    /// Nothing in the program can change it.
    Checked,
    /// The program could change it, so the standard library is checked again together with it.
    Again,
}

/// Whether the standard library has to be checked again for the declarations `own`, which are
/// those outside of it. `trait_functions` are the names of the functions of its traits.
pub(crate) fn decide(
    known: Known<'_>,
    own: &[Resolved<'_>],
    trait_functions: &UnorderedSet<Symbol>,
) -> Reuse {
    let changes_library = |declaration: &Resolved<'_>| match &declaration.signature.kind {
        SignatureKind::Trait(declared) => declared
            .members
            .iter()
            .any(|member| trait_functions.contains(&member.name)),
        SignatureKind::Impl(implementation) => {
            let is_own = is_for_own_type(known, declaration, implementation);
            !is_own
                && implementation
                    .of
                    .as_ref()
                    .is_ok_and(|of| is_in_library(known, *of))
        }
        SignatureKind::Function(_)
        | SignatureKind::Type(..)
        | SignatureKind::Const(_)
        | SignatureKind::Test
        | SignatureKind::Effect(_)
        | SignatureKind::EffectName(_)
        | SignatureKind::Unsupported => false,
    };
    if own.iter().any(changes_library) {
        Reuse::Again
    } else {
        Reuse::Checked
    }
}

/// Whether an implementation is for a type that is declared outside of the standard library, and
/// that is not a name for another type.
fn is_for_own_type(
    known: Known<'_>,
    declaration: &Resolved<'_>,
    implementation: &Implementation,
) -> bool {
    let target = &declaration.signature.types[implementation.target];
    let TypeRef::Named(item, _) = &target.content else {
        return false;
    };
    let Some(signature) = (known.signatures)(*item) else {
        return false;
    };
    let is_alias = matches!(
        signature.kind,
        SignatureKind::Type(TypeDefinition::Alias(_), _)
    );
    !is_alias && !is_in_library(known, *item)
}

fn is_in_library(known: Known<'_>, item: ItemId) -> bool {
    known.program.modules.is_in_library(item.file)
}

/// Whether a function of the program can be called from code of the standard library with type arguments
/// that the library chooses. That is so for a function with type parameters of its own in an
/// implementation of a trait of the library, such as `map` of `Iter`. Only then can types that grow
/// without end go through the library (TYP-32).
pub(crate) fn is_called_by_library(known: Known<'_>, own: &[Resolved<'_>]) -> bool {
    own.iter().any(|declaration| {
        let signature = declaration.signature;
        let Some(enclosing) = signature.enclosing else {
            return false;
        };
        let around = (known.signatures)(enclosing.item).map(|around| &around.kind);
        let Some(SignatureKind::Impl(implementation)) = around else {
            return false;
        };
        let of = implementation.of.as_ref();
        signature.generics.len() > enclosing.generics
            && of.is_ok_and(|of| is_in_library(known, *of))
    })
}
