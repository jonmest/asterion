//! The types that a trait fixes in the traits that it requires, as in
//! `trait Numbers: Iter[Item = i32]` (TYP-36).

use std::slice;

use asterion_resolve::{Bound, ParamId, Signature};
use asterion_span::{ItemId, NodeId};

use crate::context::Context;
use crate::traits::bounds;
use crate::traits::bounds::{Fixed, WrittenIn};
use crate::traits::declared;
use crate::types::display::Writer;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::written::{Source, Written};

/// What the bounds fix themselves, and then what the traits in them fix in the traits that they
/// require.
pub(crate) fn with_required(bounds: &[Bound], context: &Context<'_>) -> Vec<Fixed> {
    let mut all = bounds::fixed(bounds, context);
    let traits = bounds.iter().filter_map(|bound| bound.of.ok());
    for of in traits {
        all.extend(of_trait(of, context));
    }
    all
}

/// What a trait, and every trait that it requires, fixes after its colon.
pub(crate) fn of_trait(of: ItemId, context: &Context<'_>) -> Vec<Fixed> {
    let mut all = Vec::new();
    for item in declared::with_required(of, context) {
        let Some(declared) = context.declared_trait(item) else {
            continue;
        };
        let fixed = bounds::fixed(&declared.required, context).into_iter();
        all.extend(fixed.map(|fixed| Fixed {
            written_in: WrittenIn::Trait(item),
            ..fixed
        }));
    }
    all
}

/// Two bounds that fix the same type differently, as in `T: Numbers + Iter[Item = String]`. `all`
/// are the bounds of the type parameter `parameter` of the declaration `item`, or those after the
/// colon of the trait `item`, whose `Self` is its first type parameter.
pub(crate) fn conflict(
    item: ItemId,
    signature: &Signature,
    all: &[Bound],
    parameter: ParamId,
    context: &Context<'_>,
) -> Option<(NodeId, String)> {
    let mut types = Types::default();
    let positions = (0..signature.generics.len()).map(ParamId::new);
    let arguments: Vec<_> = positions.map(|id| types.add(Ty::Param(id))).collect();
    let of = *arguments.get(parameter.position())?;
    let source = Source::new(signature, &arguments);
    let mut seen: Vec<(Fixed, TyId)> = Vec::new();
    for bound in all {
        let mut fixed = bounds::fixed(slice::from_ref(bound), context);
        fixed.extend(
            bound
                .of
                .ok()
                .map_or_else(Vec::new, |of| of_trait(of, context)),
        );
        for fixed in fixed {
            let ty = Written::silent(*context, item, &mut types, |written| {
                written.fixed(fixed, of, source, bound.node)
            });
            let mut earlier = seen.iter();
            let earlier =
                earlier.find(|(other, _)| other.by == fixed.by && other.name == fixed.name);
            let Some((_, earlier)) = earlier else {
                seen.push((fixed, ty));
                continue;
            };
            // A type that depends on an implementation can still be the same.
            let is_certain = [ty, *earlier].iter().all(|ty| is_complete(&types, *ty));
            if *earlier != ty && is_certain {
                let writer = Writer {
                    context: *context,
                    generics: &signature.generics,
                    types: &types,
                };
                let (one, other) = writer.both(*earlier, ty);
                let (name, by) = (context.text(fixed.name), context.text(fixed.by.name));
                let message = format!("`{name}` of `{by}` cannot be both `{one}` and `{other}`");
                return Some((bound.node, message));
            }
        }
    }
    None
}

/// Whether a type contains neither associated types nor errors.
fn is_complete(types: &Types, ty: TyId) -> bool {
    let mut parts = types.all_parts(ty).into_iter();
    !parts.any(|part| matches!(types.get(part), Ty::Associated(_) | Ty::Error(_)))
}
