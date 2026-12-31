//! Checks implementations that an `opaque` type passes on from the type inside of it (MOD-17).

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{ParamId, SignatureKind, Trait};
use asterion_span::{ItemId, Symbol};
use asterion_spec::SpecRule;

use crate::checked::Evidence;
use crate::context::{Context, Implemented};
use crate::traits::contents;
use crate::traits::contents::Inside;
use crate::traits::search::Missing;
use crate::types::display::Writer;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::unify::Unifier;
use crate::types::written;
use crate::types::written::{Source, Written};

/// Checks that the type inside implements the trait, and that the trait cannot create values.
pub(crate) fn check(
    found: Implemented<'_>,
    of: ItemId,
    declared: &Trait,
    context: &Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    let place = Location::node(found.item, found.implementation.node);
    if let Some(function) = creator(declared, context) {
        let (of, function) = (context.text(of.name), context.text(function));
        let message = format!("`{of}` cannot be derived, because of its function `{function}`");
        let report = Report::new(SpecRule::MOD_17, place, message);
        let note = format!(
            "it creates values, and this module would not check them; write `impl {of} for ...`, \
             so that the module can check them"
        );
        diagnostics.error(report.note(note));
        return;
    }
    if is_circle(found, context) {
        let message = format!(
            "`{}` cannot be derived, because this type contains only itself",
            context.text(of.name)
        );
        diagnostics.error(Report::new(SpecRule::MOD_17, place, message));
        return;
    }
    let mut unifier = Unifier::default();
    let inside = contents::inside(found, context, &mut unifier);
    let Some(Inside {
        ty: whole,
        evidence: Err(missing),
    }) = inside
    else {
        return;
    };
    let Missing::Implementation { ty, of: missing } = missing else {
        diagnostics.error(Report::new(missing.rule(), place, missing.message()));
        return;
    };
    let writer = Writer {
        context: *context,
        generics: &found.signature.generics,
        types: &unifier,
    };
    let (text, name) = (writer.text(ty), context.text(missing.name));
    let message = format!("`{text}` does not implement `{name}`");
    let mut report = Report::new(SpecRule::MOD_17, place, message);
    let whole = unifier.resolve(whole);
    if whole != ty || missing != of {
        let (whole, of) = (writer.text(whole), context.text(of.name));
        report = report.note(format!("so `{whole}` does not implement `{of}` either"));
    }
    diagnostics.error(report.note(
        "for this trait, `deriving` at an `opaque` type uses the functions of the type inside of it",
    ));
}

/// The first function of a trait that gives out values of the type that implements it, and that the
/// type inside would have to provide. One with a body is not passed on (see [`gives_out_own_type`]).
fn creator(declared: &Trait, context: &Context<'_>) -> Option<Symbol> {
    let mut members = declared.members.iter().filter(|member| !member.has_body);
    let found = members.find(|member| gives_out_own_type(member.item, context));
    found.map(|member| member.name)
}

/// Whether following the functions from type to type leads back to the start, so that no type has
/// them: `opaque type A = B` and `opaque type B = A`
fn is_circle(start: Implemented<'_>, context: &Context<'_>) -> bool {
    let mut seen = vec![start.item];
    let mut next = Some(start);
    while let Some(found) = next {
        let inside = contents::inside(found, context, &mut Unifier::default());
        let Some(Ok(Evidence::Implementation { item, .. })) = inside.map(|inside| inside.evidence)
        else {
            return false;
        };
        if item == start.item {
            return true;
        }
        if seen.contains(&item) {
            return false;
        }
        seen.push(item);
        next = context.implementation(item);
    }
    false
}

/// Whether a function of a trait returns or fails with a `Self` value, or calls a function with one.
///
/// If it has a body, an `opaque` type gets the function of the trait and not the one of the type
/// inside, which could be another one. The body does not know what `Self` is, so it gets values of
/// it only from its parameters and from other functions of the traits. Those without a body give
/// none, or the trait cannot be derived, and those of required traits are the ones that the module
/// has for the `opaque` type.
pub(crate) fn gives_out_own_type(item: ItemId, context: &Context<'_>) -> bool {
    let Some(signature) = (context.signatures)(item) else {
        return false;
    };
    let SignatureKind::Function(function) = &signature.kind else {
        return false;
    };
    let mut types = Types::default();
    let generics = 0..signature.generics.len();
    let parameters = generics.map(|position| types.add(Ty::Param(ParamId::new(position))));
    let parameters: Vec<_> = parameters.collect();
    let source = Source::new(signature, &parameters);
    let function = Written::silent(*context, item, &mut types, |written| {
        written::function_types(written, function, source)
    });
    let given = [function.result, function.row].into_iter();
    given.into_iter().any(|ty| gives(&types, ty))
        || function.parameters.iter().any(|ty| takes(&types, *ty))
}

/// Whether someone who gets a value of this type can get a `Self` value from it.
fn gives(types: &Types, ty: TyId) -> bool {
    let ty = types.get(ty);
    if let Ty::Function(function) = ty {
        return gives(types, function.result)
            || gives(types, function.row)
            || function.parameters.iter().any(|ty| takes(types, *ty));
    }
    // `Self.Item` is the type that the type inside has chosen, and not this type.
    if let Ty::Associated(_) = ty {
        return false;
    }
    // The first type parameter in a trait is `Self`.
    *ty == Ty::Param(ParamId::new(0)) || ty.parts().any(|part| gives(types, part))
}

/// Whether someone who passes a value of this type can get a `Self` value back, because it contains
/// a function that is called with one.
fn takes(types: &Types, ty: TyId) -> bool {
    let ty = types.get(ty);
    if let Ty::Function(function) = ty {
        return takes(types, function.result)
            || takes(types, function.row)
            || function.parameters.iter().any(|ty| gives(types, *ty));
    }
    !matches!(ty, Ty::Associated(_)) && ty.parts().any(|part| takes(types, part))
}
