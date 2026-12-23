//! What an implementation consists of: a function for each one in the trait, and the implementations
//! of the traits that its trait requires (TYP-36).

use asterion_resolve::{AssociatedType, Member};
use asterion_span::{ItemId, NodeId, Symbol, UnorderedMap};

use crate::checked::{Evidence, Use};
use crate::checker;
use crate::context::{Context, Implemented};
use crate::program::links;
use crate::program::links::Called;
use crate::traits::functions;
use crate::traits::passed_on;
use crate::traits::search::{Instance, Missing, Search};
use crate::types::ty::{Associated, TyId, Types};
use crate::types::unify::{Mismatch, Unifier};

/// The parts of an implementation, as seen from the implementation.
#[derive(Debug)]
pub struct Contents {
    /// All types in it.
    pub types: Types,
    /// The type that it is for.
    pub target: TyId,
    /// One for each type of the trait, in the order of the trait (TYP-34).
    pub chosen: Vec<Chosen>,
    /// One for each function of the trait, in the order of the trait.
    pub functions: Vec<Part>,
    /// How its type implements the traits that its trait requires.
    pub required: Vec<Required>,
}

/// A type that an implementation chooses.
#[derive(Debug, Clone, Copy)]
pub struct Chosen {
    /// Its name.
    pub name: Symbol,
    /// What it is.
    pub ty: TyId,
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
    /// Where it comes from.
    pub source: Source,
}

/// Where a function of an implementation comes from.
#[derive(Debug)]
pub enum Source {
    /// The implementation has it. Its first type parameters are those of the implementation.
    Own(ItemId),
    /// The function in the trait has a body.
    Trait,
    /// The type inside of an `opaque` type has it (MOD-17).
    Inside(Called),
}

/// Finds the parts of an implementation. Returns `None` for everything else, and for an
/// implementation whose mistakes make them unknown.
#[must_use]
pub fn contents(item: ItemId, context: &Context<'_>) -> Option<Contents> {
    let found = context.implementation(item)?;
    let declared = context.declared_trait(found.implementation.of.ok()?)?;
    let mut unifier = Unifier::default();
    let target = functions::target(found, context, &mut unifier.types);
    if unifier.types.has_error(target) {
        return None;
    }
    let traits = required_traits(found, context);
    let required = required(found, context, target, &mut unifier);
    let inside = inside(found, context, &mut unifier);
    let chosen = chosen(found, context, target, &mut unifier);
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
    let chosen = chosen.into_iter().map(|chosen| {
        let ty = finish(chosen.ty).ok()?;
        Some(Chosen { ty, ..chosen })
    });
    let chosen = chosen.collect::<Option<_>>()?;
    let inside = match inside {
        Some(Inside { ty, evidence }) => {
            let evidence = finish_evidence(evidence.ok()?, &mut finish).ok()?;
            Some((finish(ty).ok()?, evidence))
        }
        None => None,
    };
    let own = Own { found, inside };
    let functions = declared.members.iter();
    let functions = functions.filter_map(|wanted| own.part(wanted, context));
    Some(Contents {
        chosen,
        functions: functions.collect(),
        target,
        types,
        required,
    })
}

/// An implementation, and the type inside of an `opaque` type with its evidence.
struct Own<'program> {
    found: Implemented<'program>,
    inside: Option<(TyId, Evidence)>,
}

impl Own<'_> {
    /// The function for one of the trait. Returns `None` if it is missing.
    fn part(&self, wanted: &Member, context: &Context<'_>) -> Option<Part> {
        let mut members = self.found.implementation.members.iter();
        // [MOD-17]
        let is_made_here = wanted.has_body && passed_on::gives_out_own_type(wanted.item, context);
        let source = if self.inside.is_some() && is_made_here {
            Source::Trait
        } else if let Some((ty, evidence)) = &self.inside {
            let used = Use {
                item: wanted.item,
                arguments: [*ty].into(),
                evidence: [evidence.clone()].into(),
                node: NodeId::ROOT,
            };
            Source::Inside(links::called(&used, context)?)
        } else if let Some(own) = members.find(|own| own.name == wanted.name) {
            Source::Own(own.item)
        } else {
            wanted.has_body.then_some(Source::Trait)?
        };
        Some(Part {
            name: wanted.name,
            wanted: wanted.item,
            source,
        })
    }
}

/// The types that an implementation chooses for those of its trait.
fn chosen(
    found: Implemented<'_>,
    context: &Context<'_>,
    target: TyId,
    unifier: &mut Unifier,
) -> Vec<Chosen> {
    let Some(by) = found.implementation.of.ok() else {
        return Vec::new();
    };
    let declared = context.declared_trait(by).into_iter();
    let names = declared.flat_map(|declared| &declared.types);
    // The implementation is not searched for: its type parameters stand for themselves here,
    // and a search could find several ways in which its type is the one of itself.
    let types = &mut unifier.types;
    let arguments = checker::own_parameters(found.item, found.signature, context, types);
    let own = Instance {
        arguments: arguments.into(),
        target,
    };
    let chosen = names.map(|&AssociatedType { name, .. }| {
        let mut search = Search::new(*context, found.signature, unifier);
        let ty = search.chosen_by(
            found,
            &own,
            Associated {
                of: target,
                by,
                name,
            },
        );
        let simple = search.simplify(ty, NodeId::ROOT, &mut Vec::new());
        Chosen {
            name,
            ty: simple.unwrap_or(ty),
        }
    });
    chosen.collect()
}

/// The type inside of an `opaque` type.
pub(crate) struct Inside {
    pub(crate) ty: TyId,
    /// How it implements the trait.
    pub(crate) evidence: Result<Evidence, Missing>,
}

/// The type whose functions an implementation passes on. Returns
/// `None` if the implementation has functions of its own.
pub(crate) fn inside(
    found: Implemented<'_>,
    context: &Context<'_>,
    unifier: &mut Unifier,
) -> Option<Inside> {
    let (inside, of) = (found.implementation.inside?, found.implementation.of.ok()?);
    let ty = functions::written_in(found, inside, context, &mut unifier.types);
    let evidence = if unifier.types.has_error(ty) {
        Ok(Evidence::Error)
    } else {
        Search::new(*context, found.signature, unifier).find(ty, of)
    };
    Some(Inside { ty, evidence })
}

/// How the type of an implementation implements each trait that its trait requires.
pub(crate) fn required(
    found: Implemented<'_>,
    context: &Context<'_>,
    target: TyId,
    unifier: &mut Unifier,
) -> Vec<Result<Evidence, Missing>> {
    let required = required_traits(found, context).into_iter();
    required
        .map(|of| Search::new(*context, found.signature, unifier).find(target, of))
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
