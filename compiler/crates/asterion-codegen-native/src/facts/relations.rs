//! Comparisons between values that hold on a path through a function.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::Comparison;

use super::key::{Truth, ValueKey};

/// The array lengths whose key is the same on both paths.
pub(crate) fn shared_lengths(
    left: &BTreeMap<ValueKey, ValueKey>,
    right: &BTreeMap<ValueKey, ValueKey>,
) -> BTreeMap<ValueKey, ValueKey> {
    let mut shared = BTreeMap::new();
    for (array, key) in left {
        if right.get(array) == Some(key) {
            shared.insert(*array, *key);
        }
    }
    shared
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
    known: BTreeSet<Relation>,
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
        self.known.insert(Relation {
            number,
            operator,
            left,
            right,
        });
    }

    /// The relations that hold on both of two paths.
    pub(crate) fn merge(&self, other: &Relations) -> Relations {
        let known = self.known.intersection(&other.known).copied().collect();
        Relations { known }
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
        self.known.iter().any(|relation| {
            relation.number == number
                && relation_makes(
                    relation.operator,
                    relation.left,
                    relation.right,
                    operator,
                    left,
                    right,
                )
        })
    }
}

/// Whether `known` on `(known_left, known_right)` makes `wanted` on `(left, right)` true.
fn relation_makes(
    known: Comparison,
    known_left: ValueKey,
    known_right: ValueKey,
    wanted: Comparison,
    left: ValueKey,
    right: ValueKey,
) -> bool {
    let same = known_left == left && known_right == right;
    let reversed = known_left == right && known_right == left;
    if same && implies(known, wanted) {
        return true;
    }
    reversed && implies(reverse(known), wanted)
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
