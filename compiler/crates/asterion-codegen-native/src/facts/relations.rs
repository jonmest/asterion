//! Comparisons between values that hold on a path through a function.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use asterion_mir::Comparison;

use super::key::{Truth, ValueKey};

/// The array lengths whose key is the same on both paths.
pub(crate) fn shared_lengths(
    left: &Rc<BTreeMap<ValueKey, ValueKey>>,
    right: &Rc<BTreeMap<ValueKey, ValueKey>>,
) -> Rc<BTreeMap<ValueKey, ValueKey>> {
    if Rc::ptr_eq(left, right) {
        return Rc::clone(left);
    }
    let mut shared = BTreeMap::new();
    for (array, key) in left.iter() {
        if right.get(array) == Some(key) {
            shared.insert(*array, *key);
        }
    }
    Rc::new(shared)
}

/// A comparison that holds between two value keys, for one number type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Relation {
    number: u64,
    operator: Comparison,
    left: ValueKey,
    right: ValueKey,
}

/// The ordered comparisons that hold on a path.
#[derive(Debug, Clone, Default)]
pub(crate) struct Relations {
    known: Rc<BTreeSet<Relation>>,
}

impl Relations {
    /// Records that `left operator right` holds for values of `number`.
    pub(crate) fn insert(
        &mut self,
        operator: Comparison,
        number: u64,
        left: ValueKey,
        right: ValueKey,
    ) {
        Rc::make_mut(&mut self.known).insert(Relation {
            number,
            operator,
            left,
            right,
        });
    }

    /// The relations that hold on both of two paths.
    pub(crate) fn merge(&self, other: &Relations) -> Relations {
        if Rc::ptr_eq(&self.known, &other.known) {
            return self.clone();
        }
        let known = self.known.intersection(&other.known).copied().collect();
        Relations {
            known: Rc::new(known),
        }
    }

    /// Forgets every relation about a value that does not stay. If there are none but those of `start`, all
    /// of their values do.
    pub(crate) fn keep(&mut self, start: &Relations, stays: impl Fn(ValueKey) -> bool) {
        if !Rc::ptr_eq(&self.known, &start.known) {
            let known = Rc::make_mut(&mut self.known);
            known.retain(|relation| stays(relation.left) && stays(relation.right));
        }
    }

    /// Forgets every relation that mentions any of `keys`.
    pub(crate) fn forget(&mut self, keys: &BTreeSet<ValueKey>) {
        let is_about =
            |relation: &Relation| keys.contains(&relation.left) || keys.contains(&relation.right);
        if self.known.iter().any(is_about) {
            Rc::make_mut(&mut self.known).retain(|relation| !is_about(relation));
        }
    }

    /// Whether a comparison follows from a relation that holds, or from its opposite.
    pub(crate) fn truth(
        &self,
        operator: Comparison,
        number: u64,
        left: ValueKey,
        right: ValueKey,
    ) -> Option<Truth> {
        if self.holds(operator, number, left, right) {
            return Some(Truth::Holds);
        }
        let opposite = super::interval::opposite(operator);
        self.holds(opposite, number, left, right)
            .then_some(Truth::Fails)
    }

    fn holds(&self, operator: Comparison, number: u64, left: ValueKey, right: ValueKey) -> bool {
        let wanted = Relation {
            number,
            operator,
            left,
            right,
        };
        self.known
            .iter()
            .any(|relation| relation_makes(*relation, wanted))
    }
}

/// Whether `known` makes `wanted` true.
fn relation_makes(known: Relation, wanted: Relation) -> bool {
    if known.number != wanted.number {
        return false;
    }
    let same = known.left == wanted.left && known.right == wanted.right;
    let reversed = known.left == wanted.right && known.right == wanted.left;
    (same && implies(known.operator, wanted.operator))
        || (reversed && implies(reverse(known.operator), wanted.operator))
}

/// Whether a comparison makes another one true when both compare the same two values.
fn implies(known: Comparison, wanted: Comparison) -> bool {
    known == wanted
        || matches!(
            (known, wanted),
            (
                Comparison::Less,
                Comparison::LessOrEqual | Comparison::NotEqual
            ) | (
                Comparison::Greater,
                Comparison::GreaterOrEqual | Comparison::NotEqual
            ) | (
                Comparison::Equal,
                Comparison::LessOrEqual | Comparison::GreaterOrEqual
            )
        )
}

/// A comparison with its two sides swapped.
fn reverse(operator: Comparison) -> Comparison {
    match operator {
        Comparison::Equal => Comparison::Equal,
        Comparison::NotEqual => Comparison::NotEqual,
        Comparison::Less => Comparison::Greater,
        Comparison::LessOrEqual => Comparison::GreaterOrEqual,
        Comparison::Greater => Comparison::Less,
        Comparison::GreaterOrEqual => Comparison::LessOrEqual,
    }
}
