//! Finds top-level values that need themselves (PRG-04).
//!
//! A value needs everything that its code mentions, and everything that those functions mention.
//! Whether a function is really called is not considered. Such a circle can contain several modules,
//! because a type can have its implementation in a module that others do not import.

use std::collections::VecDeque;

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::SignatureKind;
use asterion_span::{ItemId, NodeId, UnorderedMap, UnorderedSet};
use asterion_spec::SpecRule;

use crate::checked::Checked;
use crate::context::Context;
use crate::program::links;
use crate::traits::contents;
use crate::traits::contents::Source;

/// A declaration that mentions another one.
#[derive(Debug, Clone, Copy)]
struct Step {
    user: ItemId,
    used: ItemId,
    /// Where `user` mentions `used`.
    node: NodeId,
}

/// Reports top-level values that need themselves, directly or through others. `items` are all
/// declarations of the program.
pub fn circular_values<'a>(
    items: &[ItemId],
    context: &Context<'a>,
    checked: &dyn Fn(ItemId) -> Option<&'a Checked>,
) -> Diagnostics {
    let mut mentioned = UnorderedMap::default();
    for item in items {
        mentioned.insert(*item, steps_from(*item, context, checked(*item)));
    }
    let mut diagnostics = Diagnostics::default();
    let mut reported = UnorderedSet::default();
    for item in items {
        let signature = (context.signatures)(*item);
        let is_value =
            signature.is_some_and(|signature| matches!(signature.kind, SignatureKind::Const(_)));
        if !is_value || reported.contains(item) {
            continue;
        }
        if let Some(circle) = shortest_circle(*item, &mentioned) {
            for step in &circle {
                reported.insert(step.used);
            }
            diagnostics.error(describe(*item, &circle, context));
        }
    }
    diagnostics
}

/// Everything that a declaration mentions. An implementation mentions its functions.
fn steps_from(user: ItemId, context: &Context<'_>, checked: Option<&Checked>) -> Vec<Step> {
    let step = |used, node| Step { user, used, node };
    let mut steps = Vec::new();
    if let Some(checked) = checked {
        for used in &checked.uses {
            let links = links::of_use(used, context).into_iter();
            // The implementation is mentioned where the type parameter gets its type.
            let links = links.filter(|link| !link.is_open);
            steps.extend(links.map(|link| step(link.item, used.node)));
        }
        let constants = checked.constants.iter();
        steps.extend(constants.map(|used| step(used.item, used.node)));
    }
    if let Some(found) = context.implementation(user)
        && let Some(contents) = contents::contents(user, context)
    {
        let node = found.implementation.node;
        for part in &contents.functions {
            match &part.source {
                Source::Own(own) => steps.push(step(*own, node)),
                Source::Trait => steps.push(step(part.wanted, node)),
                Source::Inside(called) => {
                    let links = links::of_called(called).into_iter();
                    let links = links.filter(|link| !link.is_open);
                    steps.extend(links.map(|link| step(link.item, node)));
                }
            }
        }
        let required = contents.required.iter();
        let required = links::of_evidence(required.map(|required| &required.evidence));
        let required = required.into_iter();
        steps.extend(required.map(|link| step(link.item, node)));
    }
    steps
}

/// The steps from a declaration back to itself. The last one leads to the declaration.
fn shortest_circle(
    start: ItemId,
    mentioned: &UnorderedMap<ItemId, Vec<Step>>,
) -> Option<Vec<Step>> {
    // The step that led to each declaration.
    let mut reached: UnorderedMap<ItemId, Step> = UnorderedMap::default();
    let mut waiting = VecDeque::from([start]);
    while let Some(item) = waiting.pop_front() {
        for step in mentioned.get(&item).into_iter().flatten() {
            if reached.get(&step.used).is_some() {
                continue;
            }
            reached.insert(step.used, *step);
            if step.used == start {
                return Some(steps(start, &reached));
            }
            waiting.push_back(step.used);
        }
    }
    None
}

/// Follows a circle backwards, from its start to its start.
fn steps(start: ItemId, reached: &UnorderedMap<ItemId, Step>) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut item = start;
    while let Some(step) = reached.get(&item) {
        steps.push(*step);
        item = step.user;
        if item == start {
            break;
        }
    }
    steps.reverse();
    steps
}

fn describe(start: ItemId, circle: &[Step], context: &Context<'_>) -> Report {
    let name = |item: ItemId| context.text(item.name);
    let place = Location::node;
    let node = circle.first().map_or(NodeId::ROOT, |step| step.node);
    let message = format!(
        "the value of `{}` cannot be calculated, because it needs itself",
        name(start)
    );
    let mut report = Report::new(SpecRule::PRG_04, place(start, node), message);
    if circle.len() < 2 {
        return report;
    }
    for step in circle {
        let message = format!("`{}` uses `{}`", name(step.user), name(step.used));
        report = report.label(place(step.user, step.node), message);
    }
    report
}
