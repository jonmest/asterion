//! Finds top-level values that need themselves (PRG-04).
//!
//! A value needs everything that its code mentions, and everything that those functions mention.
//! Whether a function is really called is not considered. Such a circle never leaves a module,
//! because modules do not import each other in circles (MOD-05).

use std::collections::VecDeque;

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::ItemKind;
use asterion_span::{Anchor, FileId, ItemId, NodeId, UnorderedMap, UnorderedSet};
use asterion_spec::SpecRule;

use crate::checked::Checked;
use crate::context::Context;

/// A declaration that another one mentions, and where.
type Step = (ItemId, NodeId);

/// Reports top-level values in a module that need themselves, directly or through others.
pub fn circular_values<'a>(
    file: FileId,
    context: &Context<'a>,
    checked: &dyn Fn(ItemId) -> Option<&'a Checked>,
) -> Diagnostics {
    let mentioned = |item| -> Vec<Step> {
        let Some(checked) = checked(item) else {
            return Vec::new();
        };
        let functions = checked.uses.iter().map(|used| (used.item, used.node));
        let all = functions.chain(checked.constants.iter().copied());
        all.filter(|(item, _)| item.file == file).collect()
    };
    let mut diagnostics = Diagnostics::default();
    let mut reported = UnorderedSet::default();
    for item in &(context.program().trees)(file).items {
        if item.kind != ItemKind::Const || reported.contains(&item.id) {
            continue;
        }
        if let Some(circle) = shortest_circle(item.id, &mentioned) {
            for (item, _) in &circle {
                reported.insert(*item);
            }
            diagnostics.error(describe(item.id, &circle, context));
        }
    }
    diagnostics
}

/// The steps from a declaration back to itself. The last one leads to the declaration.
fn shortest_circle(start: ItemId, mentioned: &dyn Fn(ItemId) -> Vec<Step>) -> Option<Vec<Step>> {
    // For each declaration that was reached, the one that mentions it, and where.
    let mut reached: UnorderedMap<ItemId, Step> = UnorderedMap::default();
    let mut waiting = VecDeque::from([start]);
    while let Some(item) = waiting.pop_front() {
        for (other, node) in mentioned(item) {
            if reached.get(&other).is_some() {
                continue;
            }
            reached.insert(other, (item, node));
            if other == start {
                return Some(steps(start, &reached));
            }
            waiting.push_back(other);
        }
    }
    None
}

/// Follows a circle backwards, from its start to its start.
fn steps(start: ItemId, reached: &UnorderedMap<ItemId, Step>) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut item = start;
    while let Some((before, node)) = reached.get(&item) {
        steps.push((item, *node));
        item = *before;
        if item == start {
            break;
        }
    }
    steps.reverse();
    steps
}

fn describe(start: ItemId, circle: &[Step], context: &Context<'_>) -> Report {
    let name = |item: ItemId| context.text(item.name);
    let node = circle.first().map_or(NodeId::ROOT, |(_, node)| *node);
    let place = Location::Node(Anchor { item: start, node });
    let message = format!("`{}` needs its own value", name(start));
    let mut report = Report::new(SpecRule::PRG_04, place, message);
    if circle.len() < 2 {
        return report;
    }
    let mut user = start;
    for (item, node) in circle {
        let place = Location::Node(Anchor {
            item: user,
            node: *node,
        });
        let message = format!("`{}` uses `{}`", name(user), name(*item));
        report = report.label(place, message);
        user = *item;
    }
    report
}
