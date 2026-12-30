//! The locals that are still needed at a place in the code: those that something after it reads, and those that
//! these borrow their values from.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::LocalId;

use crate::about::About;

/// What is needed after some place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Live {
    /// The locals that something reads.
    read: BTreeSet<LocalId>,
    /// Those of them that borrow their value. There are few, also if thousands of owners are needed.
    borrowing: BTreeSet<LocalId>,
    /// The locals that others in `read` borrow from, and how many do.
    lending: BTreeMap<LocalId, u32>,
}

impl Live {
    /// Whether a local has to keep its value.
    pub(crate) fn needs(&self, local: LocalId) -> bool {
        self.is_read(local) || self.lends(local)
    }

    /// Whether something reads a local itself.
    pub(crate) fn is_read(&self, local: LocalId) -> bool {
        self.read.contains(&local)
    }

    /// Whether something reads another local that borrows from this one.
    pub(crate) fn lends(&self, local: LocalId) -> bool {
        self.lending.contains_key(&local)
    }

    /// Something reads a local.
    pub(crate) fn add(&mut self, local: LocalId, about: &About) {
        if about.is_counted(local) && self.read.insert(local) {
            for lender in about.lenders(local) {
                self.borrowing.insert(local);
                *self.lending.entry(lender).or_insert(0) += 1;
            }
        }
    }

    /// Before the place where a local gets its value, nobody needs it.
    pub(crate) fn remove(&mut self, local: LocalId, about: &About) {
        if !self.read.remove(&local) {
            return;
        }
        self.borrowing.remove(&local);
        for lender in about.lenders(local) {
            if let Some(count) = self.lending.get_mut(&lender) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    self.lending.remove(&lender);
                }
            }
        }
    }

    /// What this or another way needs.
    pub(crate) fn join(&mut self, other: &Self, about: &About) {
        for local in &other.read {
            self.add(*local, about);
        }
    }

    /// The locals that something reads and that borrow their value.
    pub(crate) fn borrowing(&self) -> impl Iterator<Item = LocalId> {
        self.borrowing.iter().copied()
    }

    /// The owners that this needs and `other` does not, the last one first.
    pub(crate) fn owners_without(&self, other: &Self, about: &About) -> Vec<LocalId> {
        let all: BTreeSet<LocalId> = (self.read.iter().chain(self.lending.keys()))
            .copied()
            .collect();
        let gone = all.into_iter().rev();
        gone.filter(|local| about.is_owner(*local) && !other.needs(*local))
            .collect()
    }
}
