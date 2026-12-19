//! Bounds of the type parameters of types and effects (TYP-20).
//!
//! `type Sorted[T: Ord] = ...` asks every place that names `Sorted[X]`, or creates such a value,
//! for `X: Ord`. Nothing passes the bound on: a function that takes a `Sorted[T]` writes `T: Ord`
//! itself, as it does for every other trait that it needs.

use asterion_diag::{Location, Report};
use asterion_resolve::Signature;
use asterion_span::ItemId;
use asterion_spec::SpecRule;

use crate::context::Context;
use crate::traits::calls;
use crate::traits::calls::Within;
use crate::traits::search;
use crate::traits::search::{Missing, Need, Search};
use crate::types::display::Writer;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Unifier;
use crate::types::written::WithBounds;

/// Whether the type parameters of a type or effect have bounds that are checked where it is named.
/// `NoFail` is for effects, and is checked where they meet a row.
pub(crate) fn has_bounds(item: ItemId, context: &Context<'_>) -> bool {
    let Some(signature) = (context.signatures)(item) else {
        return false;
    };
    let mut bounds = signature
        .generics
        .iter()
        .flat_map(|generic| &generic.bounds);
    bounds
        .any(|bound| !bound.bindings.is_empty() || bound.of.is_ok_and(|of| !context.is_no_fail(of)))
}

/// Reports the type arguments that do not fit the bounds of the types and effects that a
/// declaration names. `within` says what its own type parameters implement.
pub(crate) fn check(
    all: &[WithBounds],
    item: ItemId,
    within: Within<'_>,
    unifier: &mut Unifier,
    context: &Context<'_>,
) -> Vec<Report> {
    let mut reports = Vec::new();
    for bounded in all {
        let place = Location::node(item, bounded.node);
        if let Some(report) = check_one(bounded, place, within, unifier, context) {
            reports.push(report);
        }
    }
    reports
}

/// The first bound of `bounded` that does not hold.
fn check_one(
    bounded: &WithBounds,
    place: Location,
    within: Within<'_>,
    unifier: &mut Unifier,
    context: &Context<'_>,
) -> Option<Report> {
    let signature = (context.signatures)(bounded.item)?;
    let arguments = bounded.arguments.iter().map(|ty| unifier.resolve(*ty));
    let arguments: Box<[_]> = arguments.collect();
    if arguments.iter().any(|ty| unifier.types.has_error(*ty)) {
        return None;
    }
    for need in search::needs(signature, context) {
        let ty = *arguments.get(need.parameter)?;
        let found = Search::new(*context, within.signature, unifier).find(ty, need.of);
        if let Err(missing) = found {
            let unmet = Unmet {
                bounded,
                place,
                signature,
                need,
                whole: ty,
            };
            let report = unmet.report(&missing, within, unifier, context);
            return Some(report);
        }
    }
    let mut search = Search::new(*context, within.signature, unifier);
    let wrong = match search.wrong_fixed_types(signature, &arguments) {
        Ok(wrong) => wrong?,
        Err(missing) => {
            return Some(Report::new(missing.rule(), place, missing.message()));
        }
    };
    let writer = Writer {
        context: *context,
        generics: &within.signature.generics,
        types: &*unifier,
    };
    let (found, expected) = writer.both(wrong.found, wrong.expected);
    let (name, of) = (
        context.text(wrong.wanted.name),
        writer.text(wrong.wanted.of),
    );
    let message = format!("`{name}` of `{of}` should be `{expected}`, but is `{found}`");
    let note = format!(
        "`{}` needs this for its type parameters",
        context.text(bounded.item.name)
    );
    Some(Report::new(SpecRule::TYP_34, place, message).note(note))
}

/// A bound that does not hold.
struct Unmet<'state> {
    bounded: &'state WithBounds,
    place: Location,
    /// The signature of the type or effect.
    signature: &'state Signature,
    need: Need,
    /// The type argument.
    whole: TyId,
}

impl Unmet<'_> {
    fn report(
        &self,
        missing: &Missing,
        within: Within<'_>,
        unifier: &Unifier,
        context: &Context<'_>,
    ) -> Report {
        let Missing::Implementation { ty, of } = *missing else {
            return Report::new(missing.rule(), self.place, missing.message());
        };
        let writer = Writer {
            context: *context,
            generics: &within.signature.generics,
            types: unifier,
        };
        let message = format!(
            "`{}` does not implement `{}`",
            writer.text(ty),
            context.text(of.name)
        );
        let mut report = Report::new(SpecRule::TYP_20, self.place, message);
        if self.whole != ty || self.need.of != of {
            let (whole, wanted) = (writer.text(self.whole), context.text(self.need.of.name));
            report = report.note(format!("so `{whole}` does not implement `{wanted}` either"));
        }
        if let Ty::Param(parameter) = *unifier.get(ty) {
            return report.note(calls::how_to_ask_for(context, within, parameter, &[of]));
        }
        let Some(generic) = self.signature.generics.get(self.need.parameter) else {
            return report;
        };
        let (item, generic) = (
            context.text(self.bounded.item.name),
            context.text(generic.name),
        );
        report.note(format!(
            "`{item}` needs this for its type parameter `{generic}`"
        ))
    }
}
