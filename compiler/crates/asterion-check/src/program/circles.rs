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

/// A declaration that mentions another one.
#[derive(Debug, Clone, Copy)]
struct Step {
    user: ItemId,
    used: ItemId,
    /// Where `user` mentions `used`.
    node: NodeId,
}

/// Reports top-level values in a module that need themselves, directly or through others.
pub fn circular_values<'a>(
    file: FileId,
    context: &Context<'a>,
    checked: &dyn Fn(ItemId) -> Option<&'a Checked>,
) -> Diagnostics {
    let mentioned = |user| -> Vec<Step> {
        let Some(checked) = checked(user) else {
            return Vec::new();
        };
        let step = |used, node| Step { user, used, node };
        let functions = checked.uses.iter().map(|used| step(used.item, used.node));
        let constants = checked.constants.iter();
        let constants = constants.map(|used| step(used.item, used.node));
        let all = functions.chain(constants);
        all.filter(|step| step.used.file == file).collect()
    };
    let mut diagnostics = Diagnostics::default();
    let mut reported = UnorderedSet::default();
    for item in &(context.program().trees)(file).items {
        if item.kind != ItemKind::Const || reported.contains(&item.id) {
            continue;
        }
        if let Some(circle) = shortest_circle(item.id, &mentioned) {
            for step in &circle {
                reported.insert(step.used);
            }
            diagnostics.error(describe(item.id, &circle, context));
        }
    }
    diagnostics
}

/// The steps from a declaration back to itself. The last one leads to the declaration.
fn shortest_circle(start: ItemId, mentioned: &dyn Fn(ItemId) -> Vec<Step>) -> Option<Vec<Step>> {
    // The step that led to each declaration.
    let mut reached: UnorderedMap<ItemId, Step> = UnorderedMap::default();
    let mut waiting = VecDeque::from([start]);
    while let Some(item) = waiting.pop_front() {
        for step in mentioned(item) {
            if reached.get(&step.used).is_some() {
                continue;
            }
            reached.insert(step.used, step);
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
    let place = |item, node| Location::Node(Anchor { item, node });
    let node = circle.first().map_or(NodeId::ROOT, |step| step.node);
    let message = format!("`{}` needs its own value", name(start));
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
