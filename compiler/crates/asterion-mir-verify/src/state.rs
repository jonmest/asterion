//! What the check knows about each local at a statement, on all ways that reach it.

use std::collections::{BTreeMap, BTreeSet};

use crate::mistake::{Owned, Place, Since};
use crate::owners;
use asterion_mir::{LabelId, LocalId, Shared};

/// What a local holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    /// No value yet.
    Nothing,
    /// A value whose reference someone else owns: a parameter, or a value read from somewhere
    /// else before its `Dup`. Before the counts are added, every value is held like this.
    Borrowed,
    /// A value with this many references that the local owns, at least one.
    Owned(u32),
    /// A value read from another local, used after that base changed, so it may be freed.
    Invalidated(LocalId),
    /// A value whose reference the local let go of or handed over, so it may be freed.
    Released,
    /// Different things on different ways, none of them a reference that the local owns.
    Mixed,
}

impl Held {
    /// How many references the local owns.
    pub(crate) fn owned(self) -> u32 {
        match self {
            Held::Owned(count) => count,
            Held::Nothing
            | Held::Borrowed
            | Held::Invalidated(_)
            | Held::Released
            | Held::Mixed => 0,
        }
    }
}

/// What a local holds, and where it last changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Slot {
    /// What it holds.
    pub(crate) held: Held,
    /// Where it last changed.
    pub(crate) since: Since,
    /// For a borrowed value, the local whose object it was read from.
    pub(crate) base: Option<LocalId>,
    /// Whether a field of the object was changed in place under a reuse check.
    pub(crate) in_place: bool,
}

impl Slot {
    /// A local that holds this since a statement.
    pub(crate) fn at(held: Held, place: Place) -> Slot {
        Slot {
            held,
            since: Since(Some(place)),
            base: None,
            in_place: false,
        }
    }

    /// How many references it owns, and since where.
    pub(crate) fn owned(self) -> Owned {
        Owned {
            count: self.held.owned(),
            since: self.since,
        }
    }
}

/// What each local holds at a statement, by its position. `None` where no way reaches it.
/// The ways after a branch share what neither of them changed, so that a branch costs little in a function
/// with thousands of locals.
pub(crate) type Flow = Option<Shared<Slot>>;

/// Two ways that meet disagree about what a local owns.
pub(crate) struct Disagreement {
    /// The position of the local.
    pub(crate) local: usize,
    /// What it owns on the one way.
    pub(crate) one: Owned,
    /// What it owns on the other.
    pub(crate) other: Owned,
}

/// What holds where two ways meet, and the locals on which they disagree about what is owned.
/// For those, the first way counts, so that one mistake does not lead to others.
pub(crate) fn meet(one: Flow, other: Flow, disagreements: &mut Vec<Disagreement>) -> Flow {
    let (one, other) = match (one, other) {
        (None, flow) | (flow, None) => return flow,
        (Some(one), Some(other)) => (one, other),
    };
    let mut met = one.clone();
    for local in one.differences(&other) {
        let (Some(left), Some(right)) = (one.get(local), other.get(local)) else {
            continue;
        };
        if left.held.owned() != right.held.owned() {
            disagreements.push(Disagreement {
                local,
                one: left.owned(),
                other: right.owned(),
            });
        } else if let Some(slot) = met.get_mut(local) {
            slot.in_place |= right.in_place;
            if left.held != right.held || left.base != right.base {
                slot.held = Held::Mixed;
                slot.base = None;
            }
        }
    }
    Some(met)
}

/// A loop or block around the current statement.
pub(crate) struct Frame {
    pub(crate) label: LabelId,
    /// The loop or block itself.
    pub(crate) place: Place,
    /// How many blocks are around it.
    pub(crate) outside: usize,
    /// What holds on the ways that `Break` leaves it.
    pub(crate) breaks: Flow,
    /// What holds on the ways that `Continue` starts its next round.
    pub(crate) continues: Flow,
}

/// A block around the current statement that some locals are at home in.
pub(crate) struct Home {
    /// These locals.
    pub(crate) locals: Vec<LocalId>,
    /// What held at the start of the block.
    pub(crate) start: Flow,
}

impl Home {
    /// Forgets what a way that leaves the block did to the locals that are at home there: they had no value
    /// before, and nothing outside names them. One that still owns a reference is left as it is, so that the
    /// mistake is found, and so is one that another local was read from.
    pub(crate) fn leave(&self, flow: &mut Flow, read_from: &BTreeMap<LocalId, BTreeSet<LocalId>>) {
        let (Some(slots), Some(start)) = (flow, &self.start) else {
            return;
        };
        for local in self.locals.iter().rev() {
            let Some(position) = owners::position(*local) else {
                continue;
            };
            let holds = |held: &Slot| held.held;
            let is_new = start.get(position).map(holds) == Some(Held::Nothing);
            let is_owner = slots
                .get(position)
                .is_some_and(|slot| slot.held.owned() > 0);
            let mut readers = read_from.get(local).into_iter().flatten();
            let is_read = readers.any(|reader| {
                let reader = owners::position(*reader).and_then(|reader| slots.get(reader));
                reader.is_some_and(|reader| reader.base == Some(*local))
            });
            if is_new && !is_owner && !is_read {
                slots.take_back([position], start);
            }
        }
    }
}

/// Whether two states say the same about what every local holds, wherever it changed.
pub(crate) fn same_holdings(one: &Flow, other: &Flow) -> bool {
    match (one, other) {
        (None, None) => true,
        (Some(one), Some(other)) => one.differences(other).into_iter().all(|local| {
            let same = |left: &Slot, right: &Slot| {
                left.held == right.held
                    && left.base == right.base
                    && left.in_place == right.in_place
            };
            let both = one.get(local).zip(other.get(local));
            both.is_some_and(|(left, right)| same(left, right))
        }),
        (None, Some(_)) | (Some(_), None) => false,
    }
}
