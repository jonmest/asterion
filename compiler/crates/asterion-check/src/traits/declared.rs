//! Checks the traits that a trait requires (TYP-36).

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{ParamId, Trait};
use asterion_span::{ItemId, UnorderedSet};
use asterion_spec::SpecRule;

use crate::context::Context;
use crate::traits::{bounds, required};

/// Checks the traits after the colon in `trait Ord: Eq`.
pub(crate) fn check(
    item: ItemId,
    declared: &Trait,
    context: &Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    for bound in &declared.required {
        let Ok(required) = bound.of else { continue };
        if let Some((rule, message)) = problem(item, required, context) {
            diagnostics.error(Report::new(rule, Location::node(item, bound.node), message));
        }
    }
    let problem = bounds::problem_of_bounds(&declared.required, context).or_else(|| {
        let signature = context.trait_signature(item)?;
        // `Self` is the first type parameter of a trait.
        let own = ParamId::new(0);
        let conflict = required::conflict(item, signature, &declared.required, own, context);
        conflict.map(|(node, message)| (node, SpecRule::TYP_36, message))
    });
    if let Some((node, rule, message)) = problem {
        diagnostics.error(Report::new(rule, Location::node(item, node), message));
    }
}

fn problem(item: ItemId, required: ItemId, context: &Context<'_>) -> Option<(SpecRule, String)> {
    if context.is_no_fail(required) {
        let message = "`NoFail` is only for effects, so a trait cannot require it";
        return Some((SpecRule::EFF_45, message.to_owned()));
    }
    let name = context.text(item.name);
    let is_circle = with_required(required, context).contains(&item);
    is_circle.then(|| {
        let message = format!("`{name}` cannot require itself, directly or through other traits");
        (SpecRule::TYP_36, message)
    })
}

/// A trait and all traits that it requires, each of them once.
pub(crate) fn with_required(item: ItemId, context: &Context<'_>) -> Vec<ItemId> {
    let mut seen = UnorderedSet::default();
    let mut found = Vec::new();
    let mut left = vec![item];
    while let Some(item) = left.pop() {
        if !seen.insert(item) {
            continue;
        }
        found.push(item);
        if let Some(declared) = context.declared_trait(item) {
            left.extend(declared.required.iter().filter_map(|bound| bound.of.ok()));
        }
    }
    found
}
