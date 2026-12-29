//! What the facts keep when the walk leaves a block.
//!
//! The locals that are at home in the block are named by nothing outside of it. So of the values that were
//! made in it, only those stay known that another local holds then, and those that they were made from. This
//! loses nothing that somebody can ask for, and keeps the facts small: each arm of a long `match` would
//! otherwise carry along the values of all arms before it.

use std::collections::BTreeSet;
use std::rc::Rc;

use asterion_mir::LocalId;

use super::key::{Facts, KeyInfo, TruthSource, ValueKey};

/// A block around the current statement.
pub(super) struct Home {
    /// The locals that are at home in it.
    pub(super) locals: Vec<LocalId>,
    /// What was known at its start.
    pub(super) start: Facts,
}

impl Home {
    /// Forgets what nobody can ask for after the block.
    pub(super) fn leave(&self, facts: &mut Facts) {
        let start = &self.start;
        let positions = self.locals.iter();
        let positions = positions.filter_map(|local| usize::try_from(local.0).ok());
        facts.locals.take_back(positions, &start.locals);
        let kept = self.kept(facts);
        let infos: Vec<(ValueKey, KeyInfo)> = kept
            .iter()
            .filter_map(|key| Some((*key, facts.info.get(key.0)?.clone())))
            .collect();
        facts.info.shorten(start.info.len(), &start.info);
        for (key, info) in infos {
            facts.info.grow(key.0 + 1, &KeyInfo::default());
            if let Some(slot) = facts.info.get_mut(key.0) {
                *slot = info;
            }
        }
        let stays = |key: ValueKey| key.0 < start.next || kept.contains(&key);
        facts.relations.keep(&start.relations, stays);
        if !Rc::ptr_eq(&facts.lengths, &start.lengths) {
            Rc::make_mut(&mut facts.lengths)
                .retain(|array, length| stays(*array) && stays(*length));
        }
    }

    /// The values made in the block that can still be asked for: those of the locals that changed, the
    /// lengths of arrays, and what the truth of a condition among them comes from.
    fn kept(&self, facts: &Facts) -> BTreeSet<ValueKey> {
        let changed = facts.locals.differences(&self.start.locals).into_iter();
        let changed = changed.filter_map(|position| facts.locals.get(position).copied());
        let mut left: Vec<ValueKey> = changed.collect();
        if !Rc::ptr_eq(&facts.lengths, &self.start.lengths) {
            let is_old = |array: &ValueKey| array.0 < self.start.next;
            let old = facts.lengths.iter().filter(|(array, _)| is_old(array));
            left.extend(old.map(|(_, length)| *length));
        }
        let mut kept = BTreeSet::new();
        while let Some(key) = left.pop() {
            if key.0 < self.start.next || !kept.insert(key) {
                continue;
            }
            left.extend(facts.lengths.get(&key).copied());
            match facts.info.get(key.0).and_then(KeyInfo::truth) {
                Some(
                    TruthSource::Number {
                        left: one,
                        right: other,
                        ..
                    }
                    | TruthSource::Word {
                        left: one,
                        right: other,
                        ..
                    },
                ) => left.extend([one, other]),
                Some(TruthSource::Not(one)) => left.push(one),
                None => {}
            }
        }
        kept
    }
}
