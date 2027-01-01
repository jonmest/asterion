//! Comparisons between values that hold on a path through a function.

use std::rc::Rc;

use asterion_mir::Comparison;

use super::key::{Truth, ValueKey};

/// A comparison that holds between two value keys, for one number type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Relation {
    number: u64,
    operator: Comparison,
    left: ValueKey,
    right: ValueKey,
}

/// The comparisons that hold on a path between one value and values that were made before it. There are few: a value
/// that is compared with many others, as that of a `match`, was made before them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Relations {
    known: Option<Rc<Vec<Relation>>>,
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
        let relation = Relation {
            number,
            operator,
            left,
            right,
        };
        if !self.all().contains(&relation) {
            Rc::make_mut(self.known.get_or_insert_default()).push(relation);
        }
    }

    fn all(&self) -> &[Relation] {
        self.known.as_ref().map_or(&[], |known| known.as_slice())
    }

    /// Keeps only the relations whose two values are older than `limit`.
    pub(super) fn retain_below(&mut self, limit: usize) {
        let Some(known) = self.known.as_mut() else {
            return;
        };
        let kept: Vec<Relation> = known
            .iter()
            .copied()
            .filter(|relation| relation.left.0 < limit && relation.right.0 < limit)
            .collect();
        *known = Rc::new(kept);
        if known.is_empty() {
            self.known = None;
        }
    }

    /// The relations that hold on both of two paths.
    pub(crate) fn known_to_both(&self, other: &Relations) -> Relations {
        let own = self.all().iter().copied();
        let both: Vec<Relation> = own
            .filter(|relation| other.all().contains(relation))
            .collect();
        Relations {
            known: (!both.is_empty()).then(|| Rc::new(both)),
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
        self.all()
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
