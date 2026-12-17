//! What an implementation consists of: a function for each one in the trait, and the implementations
//! of the traits that its trait requires (TYP-36).

use asterion_resolve::ParamId;
use asterion_span::{ItemId, Symbol, UnorderedMap};

use crate::checked::Evidence;
use crate::context::{Context, Implemented};
use crate::traits::functions;
use crate::traits::search::{Missing, Search};
use crate::types::ty::{Ty, TyId, Types};
use crate::types::unify::{Mismatch, Unifier};
use crate::types::written;

/// The parts of an implementation, as seen from the implementation.
#[derive(Debug)]
pub struct Contents {
    /// All types in it.
    pub types: Types,
    /// One for each function of the trait, in the order of the trait.
    pub functions: Vec<Part>,
    /// How its type implements the traits that its trait requires.
    pub required: Vec<Required>,
}

/// How the type of an implementation implements a trait that its trait requires.
#[derive(Debug)]
pub struct Required {
    /// The trait.
    pub of: ItemId,
    /// How.
    pub evidence: Evidence,
}

/// A function of an implementation.
#[derive(Debug)]
pub struct Part {
    /// Its name.
    pub name: Symbol,
    /// The function in the trait.
    pub wanted: ItemId,
    /// Its own function. If it has none, this is the one in the trait, which has a body.
    pub item: ItemId,
    /// What the type parameters stand for that come from around the function.
    pub arguments: Box<[TyId]>,
}

/// Finds the parts of an implementation. Returns `None` for everything else, and for an
/// implementation whose mistakes make them unknown.
pub fn contents(item: ItemId, context: &Context<'_>) -> Option<Contents> {
    let found = context.implementation(item)?;
    let declared = context.declared_trait(found.implementation.of.ok()?)?;
    if written::has_row_parameters(found.signature) {
        return None;
    }
    let mut unifier = Unifier::new();
    let target = functions::target(found, context, &mut unifier.types);
    if unifier.types.has_error(target) {
        return None;
    }
    let traits = required_traits(found, context);
    let required = required(found, context, target, &mut unifier);
    let mut types = Types::default();
    let mut done = UnorderedMap::default();
    let mut finish = |ty| unifier.finish(ty, &mut types, &mut done, 0);
    let required = traits.into_iter().zip(required).map(|(of, found)| {
        let evidence = found.unwrap_or(Evidence::Error);
        let evidence = finish_evidence(evidence, &mut finish).unwrap_or(Evidence::Error);
        Required { of, evidence }
    });
    let required = required.collect();
    let target = finish(target).ok()?;
    let parameters = (0..found.signature.generics.len()).map(ParamId::new);
    let parameters: Box<[_]> = parameters.map(|id| types.add(Ty::Param(id))).collect();
    let own = &found.implementation.members;
    let functions = declared.members.iter().filter_map(|wanted| {
        if let Some(own) = own.iter().find(|own| own.name == wanted.name) {
            return Some(Part {
                name: wanted.name,
                wanted: wanted.item,
                item: own.item,
                arguments: parameters.clone(),
            });
        }
        wanted.has_body.then(|| Part {
            name: wanted.name,
            wanted: wanted.item,
            item: wanted.item,
            arguments: [target].into(),
        })
    });
    Some(Contents {
        functions: functions.collect(),
        types,
        required,
    })
}

/// How the type of an implementation implements each trait that its trait requires.
pub(crate) fn required(
    found: Implemented<'_>,
    context: &Context<'_>,
    target: TyId,
    unifier: &mut Unifier,
) -> Vec<Result<Evidence, Missing>> {
    let generics = &found.signature.generics;
    let required = required_traits(found, context).into_iter();
    required
        .map(|of| Search::new(*context, generics, unifier).find(target, of))
        .collect()
}

fn required_traits(found: Implemented<'_>, context: &Context<'_>) -> Vec<ItemId> {
    let declared = found.implementation.of.ok();
    let declared = declared.and_then(|of| context.declared_trait(of));
    let required = declared.iter().flat_map(|declared| &declared.required);
    let mut traits = Vec::new();
    let required = required.filter_map(|bound| bound.of.ok());
    for of in required {
        if !traits.contains(&of) {
            traits.push(of);
        }
    }
    traits
}

/// Replaces the variables that are left in evidence after a search.
pub(crate) fn finish_evidence(
    evidence: Evidence,
    finish: &mut dyn FnMut(TyId) -> Result<TyId, Mismatch>,
) -> Result<Evidence, Mismatch> {
    let Evidence::Implementation {
        item,
        arguments,
        evidence,
    } = evidence
    else {
        return Ok(evidence);
    };
    let arguments = arguments.iter().map(|ty| finish(*ty));
    let arguments = arguments.collect::<Result<_, _>>()?;
    let evidence = evidence.into_iter();
    let evidence = evidence.map(|evidence| finish_evidence(evidence, finish));
    Ok(Evidence::Implementation {
        item,
        arguments,
        evidence: evidence.collect::<Result<_, _>>()?,
    })
}
