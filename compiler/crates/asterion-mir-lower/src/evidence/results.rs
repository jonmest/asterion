//! The class of what a function of an implementation gives back, as a closure forwards it.

use asterion_core::{Evidence, TraitFunction, Ty, Used};
use asterion_mir::{Class, LocalId, TypeBit};

use crate::context::Context;
use crate::evidence::members::Forwarding;
use crate::problem::Lowered;
use crate::types::TypeScope;

/// The class of the result of calling what `forwarding.used` names from the closure of its implementation.
pub(super) fn implementation_result_class(
    context: &Context<'_>,
    forwarding: &Forwarding<'_, '_>,
) -> Lowered<Class> {
    let Forwarding {
        given,
        used,
        implementation,
        wanted,
        forwarded,
    } = *forwarding;
    let signature = context.signature(used.function)?;
    let own = Evidence::Implementation {
        id: implementation.id,
        types: implementation
            .type_parameters
            .iter()
            .cloned()
            .map(Ty::Parameter)
            .collect(),
        evidence: Vec::new().into_boxed_slice(),
    };
    let evidence: Box<[Evidence]> = used
        .evidence
        .iter()
        .map(|given| match given {
            Evidence::Own => own.clone(),
            given @ (Evidence::Parameter { .. } | Evidence::Implementation { .. }) => given.clone(),
        })
        .collect();
    let replaced = Used {
        function: used.function,
        types: used.types.clone(),
        evidence,
        member: used.member.clone(),
    };
    let types = function_scope(given.types, wanted, forwarded.types);
    let result = context.called_type(&signature.result, &replaced, &types)?;
    context.class(&result, &types)
}

/// The types of an implementation and of the trait function whose closure forwards it. The word of the function's
/// type parameters is a parameter of the closure when the function has any of its own.
fn function_scope(
    scope: &TypeScope,
    wanted: &TraitFunction,
    types_word: Option<LocalId>,
) -> TypeScope {
    let Some(types_word) = types_word else {
        return scope.clone();
    };
    let mut names = scope.names.clone();
    let old_parameters = names.parameters.len();
    let old_total = old_parameters + names.chosen.len();
    let mut parameter_sources: Vec<TypeBit> = Vec::with_capacity(old_total);
    for position in 0..old_parameters {
        match scope.bit(position) {
            Ok(bit) => parameter_sources.push(bit),
            Err(_) => return scope.clone(),
        }
    }
    let mut chosen_sources: Vec<TypeBit> = Vec::with_capacity(names.chosen.len());
    for position in old_parameters..old_total {
        match scope.bit(position) {
            Ok(bit) => chosen_sources.push(bit),
            Err(_) => return scope.clone(),
        }
    }
    for (position, name) in wanted.type_parameters.iter().enumerate() {
        if names.parameters.iter().any(|other| other == name) {
            continue;
        }
        names.parameters.push(name.clone());
        let Ok(bit) = u32::try_from(position) else {
            return scope.clone();
        };
        parameter_sources.push(TypeBit::From {
            types: types_word,
            bit,
        });
    }
    parameter_sources.extend(chosen_sources);
    let sources = parameter_sources;
    let bits = scope.bits.unwrap_or(types_word);
    TypeScope {
        names,
        bits: Some(bits),
        sources,
        ..scope.clone()
    }
}
