//! What each local holds along the walk: how many references it owns, and what taking, handing
//! over, and letting go of one does to it (ARC-19).

use std::collections::BTreeSet;

use crate::check::Stage;
use crate::mistake::{Place, Since, What};
use crate::state::{Held, Slot};
use crate::walk::Walker;
use asterion_mir::{Class, LocalId};

impl Walker<'_, '_> {
    /// What a local holds when it gets a value with a reference of its own.
    pub(super) fn new_value(&self, local: LocalId) -> Held {
        if self.is_counted(local) {
            Held::Owned(1)
        } else {
            Held::Borrowed
        }
    }

    /// Gives a local what it holds now. Its old value must not have references that it owns.
    pub(super) fn give(&mut self, local: LocalId, held: Held, place: Place) {
        let Some(slot) = self.slot(local) else {
            return;
        };
        let old = *slot;
        *slot = Slot::at(held, place);
        if old.held.owned() > 0 {
            let owned = old.held.owned();
            let what = What::Overwritten {
                owned,
                since: old.since,
            };
            self.reporter.about(Some(local), Some(place), what);
        }
    }

    /// Reads a local, which must have a value that may still be alive.
    pub(super) fn use_local(&mut self, local: LocalId, place: Place) {
        let Some(slot) = self.known(local) else {
            return;
        };
        if slot.in_place {
            self.reporter
                .about(Some(local), Some(place), What::UsedAfterInPlaceChange);
            return;
        }
        self.use_local_held(local, place);
    }

    /// Reads a local for a count or a write of its object, which does not read its value.
    pub(super) fn use_local_for_count(&mut self, local: LocalId, place: Place) {
        if self.known(local).is_some() {
            self.use_local_held(local, place);
        }
    }

    fn use_local_held(&mut self, local: LocalId, place: Place) {
        let Some(slot) = self.known(local) else {
            return;
        };
        let what = match slot.held {
            Held::Borrowed | Held::Owned(_) => return,
            Held::Nothing => What::NoValue,
            Held::Mixed => What::MaybeNoValue(slot.since),
            Held::Released => What::UsedAfterRelease(slot.since),
            Held::Invalidated(base) => What::UsedAfterBaseChanged {
                base,
                since: slot.since,
            },
        };
        self.reporter.about(Some(local), Some(place), what);
    }

    /// Records that a local may have changed or escaped at this statement.
    pub(super) fn touch(&mut self, local: LocalId, place: Place) {
        if let Some(slot) = self.slot(local) {
            slot.since = Since(Some(place));
        }
    }

    /// Hands over a reference that the local owns: to an object, `Set`, or the caller.
    pub(super) fn hand_over(&mut self, local: LocalId, place: Place) {
        if !self.is_counted(local) {
            self.use_local(local, place);
            return;
        }
        self.use_types(local, place);
        let left = self.left_after(local);
        let Some(slot) = self.slot(local) else {
            return;
        };
        let what = match slot.held {
            Held::Owned(count) => {
                *slot = Slot::at(fewer(count, left), place);
                None
            }
            Held::Borrowed => Some(What::HandOverNotOwned(slot.since)),
            Held::Nothing => Some(What::NoValue),
            Held::Mixed => Some(What::MaybeNoValue(slot.since)),
            Held::Released => Some(What::UsedAfterRelease(slot.since)),
            Held::Invalidated(base) => Some(What::UsedAfterBaseChanged {
                base,
                since: slot.since,
            }),
        };
        match what {
            Some(what) => self.reporter.about(Some(local), Some(place), what),
            None => self.invalidate(local, place),
        }
    }

    pub(super) fn dup(&mut self, local: LocalId, place: Place) {
        if !self.may_count(local, place) {
            return;
        }
        self.use_local_for_count(local, place);
        let Some(slot) = self.slot(local) else {
            return;
        };
        match slot.held {
            Held::Borrowed => *slot = Slot::at(Held::Owned(1), place),
            Held::Owned(count) => *slot = Slot::at(Held::Owned(count.saturating_add(1)), place),
            Held::Nothing | Held::Mixed | Held::Released | Held::Invalidated(_) => {}
        }
    }

    pub(super) fn drop_local(&mut self, local: LocalId, place: Place) {
        if !self.may_count(local, place) {
            return;
        }
        let left = self.left_after(local);
        let Some(slot) = self.slot(local) else {
            return;
        };
        let what = match slot.held {
            Held::Owned(count) => {
                *slot = Slot::at(fewer(count, left), place);
                return;
            }
            Held::Borrowed | Held::Released => What::ReleaseNotOwned(slot.since),
            Held::Nothing => What::ReleaseWithoutValue,
            Held::Mixed => What::MaybeNoValue(slot.since),
            Held::Invalidated(base) => What::UsedAfterBaseChanged {
                base,
                since: slot.since,
            },
        };
        self.reporter.about(Some(local), Some(place), what);
    }

    /// Whether `Dup` or `Drop` may change the count of a local here, after reporting why not.
    pub(super) fn may_count(&mut self, local: LocalId, place: Place) -> bool {
        let what = match (self.stage, self.reporter.class(local)) {
            (_, None) => return false,
            (Stage::Lowered, Some(_)) => What::CountTooEarly,
            (Stage::Counted, Some(Class::Number)) => What::CountOfNumber,
            (Stage::Counted, Some(Class::Object | Class::Unknown { .. })) => {
                self.use_types(local, place);
                return true;
            }
        };
        self.reporter.about(Some(local), Some(place), what);
        false
    }

    /// A local whose class depends on a type parameter needs the local with the bits whenever its
    /// count changes.
    pub(super) fn use_types(&mut self, local: LocalId, place: Place) {
        if let Some(Class::Unknown { types, .. }) = self.reporter.class(local) {
            self.use_local(types, place);
        }
    }

    /// An end of the function: no local may own a reference any more.
    pub(super) fn end(&mut self, place: Place) {
        let Some(slots) = self.flow.take() else {
            return;
        };
        // Where the last end without a mistake had the same, nothing is owned. Most ways out of a long
        // function have nearly all locals in common.
        let mut is_clean = true;
        for position in slots.differences(&self.without_owned) {
            let Some(slot) = slots.get(position) else {
                continue;
            };
            let owned = slot.held.owned();
            let Ok(id) = u32::try_from(position) else {
                break;
            };
            if owned > 0 {
                let what = What::LeftOwned {
                    owned,
                    since: slot.since,
                };
                self.reporter.about(Some(LocalId(id)), Some(place), what);
                is_clean = false;
            }
        }
        if is_clean {
            self.without_owned = slots;
        }
    }

    /// What a local holds here, if a way reaches here and the local exists.
    pub(super) fn known(&self, local: LocalId) -> Option<Slot> {
        self.flow.as_ref()?.get(position(local)?).copied()
    }

    /// The same, to change it.
    pub(super) fn slot(&mut self, local: LocalId) -> Option<&mut Slot> {
        let position = position(local)?;
        self.flow.as_mut()?.get_mut(position)
    }

    /// What a local holds once it owns no references any more: a parameter is still borrowed from
    /// the caller, and the value of another local is gone.
    pub(super) fn left_after(&self, local: LocalId) -> Held {
        if self.reporter.code.parameters.contains(&local) {
            Held::Borrowed
        } else {
            Held::Released
        }
    }

    /// Remembers the local whose field a borrowed local was read from.
    pub(super) fn set_base(&mut self, local: LocalId, base: LocalId) {
        if let Some(slot) = self.slot(local)
            && slot.held == Held::Borrowed
        {
            slot.base = Some(base);
            self.read_from.entry(base).or_default().insert(local);
        }
    }

    /// Marks the borrowed locals read through `base`, and through them, as invalidated.
    pub(super) fn invalidate(&mut self, base: LocalId, place: Place) {
        let mut queue = vec![base];
        let mut seen = BTreeSet::new();
        while let Some(current) = queue.pop() {
            if seen.insert(current) {
                let found = self.invalidate_base(current, place);
                queue.extend(found);
            }
        }
    }

    /// Marks the borrowed locals that depend on `base` as invalidated, and gives them back.
    fn invalidate_base(&mut self, base: LocalId, place: Place) -> Vec<LocalId> {
        let mut found = Vec::new();
        // Only these can have it as their base here, and there are few of them.
        for local in self.read_from.get(&base).cloned().unwrap_or_default() {
            let is_from_base = self
                .known(local)
                .is_some_and(|slot| slot.held == Held::Borrowed && slot.base == Some(base));
            if is_from_base && let Some(slot) = self.slot(local) {
                *slot = Slot {
                    held: Held::Invalidated(base),
                    since: Since(Some(place)),
                    base: None,
                    in_place: slot.in_place,
                };
                found.push(local);
            }
        }
        found
    }

    /// Whether the check counts the references of a local.
    pub(super) fn is_counted(&self, local: LocalId) -> bool {
        self.stage == Stage::Counted && self.reporter.class(local).is_some_and(Class::is_counted)
    }
}

/// What a local holds after it let go of one of `count` references, where `left` is what it holds
/// once it owns none.
fn fewer(count: u32, left: Held) -> Held {
    match count.saturating_sub(1) {
        0 => left,
        more => Held::Owned(more),
    }
}

pub(super) fn position(LocalId(local): LocalId) -> Option<usize> {
    usize::try_from(local).ok()
}
