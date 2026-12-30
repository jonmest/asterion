//! What the facts keep when the walk leaves a block.
//!
//! The locals that are at home in the block are named by nothing outside of it. So of the values that were
//! made in it, only those stay known that another local holds then, and those that they were made from. This
//! loses nothing that somebody can ask for, and keeps the facts small: each arm of a long `match` would
//! otherwise carry along the values of all arms before it.

use std::collections::BTreeSet;

use asterion_mir::Stay;

use super::key::{Facts, KeyInfo, TruthSource, ValueKey};

/// A block around the current statement.
pub(super) struct Home {
    /// The locals that are at home in it and that were named so far, without those that nothing names any more.
    pub(super) locals: BTreeSet<Stay>,
    /// What was known at its start.
    pub(super) start: Facts,
}

fn positions<'stay>(stays: impl IntoIterator<Item = &'stay Stay>) -> impl Iterator<Item = usize> {
    let stays = stays.into_iter();
    stays.filter_map(|stay| usize::try_from(stay.local.0).ok())
}

impl Home {
    /// Forgets which values these locals have, because nothing names them any more.
    pub(super) fn forget(&mut self, gone: &[Stay], facts: &mut Facts) {
        facts.locals.take_back(positions(gone), &self.start.locals);
        for stay in gone {
            self.locals.remove(stay);
        }
    }

    /// Forgets what nobody can ask for after the block.
    pub(super) fn leave(&self, facts: &mut Facts) {
        let start = &self.start;
        facts
            .locals
            .take_back(positions(&self.locals), &start.locals);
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
    }

    /// The values made in the block that can still be asked for: those of the locals that changed, the
    /// lengths of arrays, and what the truth of a condition among them comes from.
    fn kept(&self, facts: &Facts) -> BTreeSet<ValueKey> {
        let changed = facts.locals.differences(&self.start.locals).into_iter();
        let changed = changed.filter_map(|position| facts.locals.get(position).copied());
        let mut left: Vec<ValueKey> = changed.collect();
        let old = facts.info.differences_in_both(&self.start.info);
        let old = old.into_iter().filter_map(|key| facts.info.get(key));
        left.extend(old.filter_map(KeyInfo::length));
        let mut kept = BTreeSet::new();
        while let Some(key) = left.pop() {
            if key.0 < self.start.next || !kept.insert(key) {
                continue;
            }
            let info = facts.info.get(key.0);
            left.extend(info.and_then(KeyInfo::length));
            match info.and_then(KeyInfo::truth) {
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
