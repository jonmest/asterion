//! The declarations of the standard library that targets write in a faster way than their code
//! says (EXP-19).

use asterion_span::ItemId;

use crate::traits::Used;
use crate::ty::{Integer, Ty};

/// The declarations of the standard library that targets know. The step that makes Core finds them
/// (decision 0074), so no target looks for a name or a file. Each is `None` if the program was compiled
/// without it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    /// The effect `Fail`. A program can have another effect with this name, as with those of the types below.
    pub fail: Option<ItemId>,
    /// The type `Option`.
    pub option: Option<ItemId>,
    /// The type `Result`.
    pub result: Option<ItemId>,
    /// The trait `Ord`.
    pub ord: Option<ItemId>,
    /// The type `Map`, whose keys are found by their hashes (decision 0115).
    pub map: Option<ItemId>,
    /// The type `Set`, which is a `Map` inside.
    pub set: Option<ItemId>,
    /// The functions `compare` of `Ord` for the types that the language itself compares. The implementations
    /// are not in a program that has no other use for them.
    pub orders: Vec<OrderOf>,
    /// The trait `Iter`.
    pub iter: Option<ItemId>,
    /// The functions of traits that a number in generic code calls, such as `Numeric.from_u64`.
    pub literals: Vec<ItemId>,
    /// The traits whose functions compare and calculate with numbers.
    pub calculating: Vec<ItemId>,
    /// How `Iter` goes through the collections of the library.
    pub walks: Vec<Walk>,
    /// The function that `a..b` calls.
    pub range_without_end: Option<ItemId>,
    /// The function that `a..=b` calls.
    pub range_with_end: Option<ItemId>,
    /// `enumerate` of an array.
    pub enumerate: Option<ItemId>,
    /// `zip` of an array.
    pub zip: Option<ItemId>,
}

/// How a type is compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderOf {
    /// The type.
    pub ty: Ty,
    /// Its function `compare`.
    pub compare: ItemId,
}

/// The implementation of `Iter` for a collection of the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Walk {
    /// The collection.
    pub through: Collection,
    /// Its function `start`.
    pub start: ItemId,
    /// Its function `next`.
    pub next: ItemId,
}

/// A type of the library that a loop goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collection {
    /// `Range[T]`
    Range,
    /// `Array[T]`
    Array,
    /// `List[T]`
    List,
    /// `Queue[T]`
    Queue,
    /// `Map[K, V]`
    Map,
    /// `Set[T]`
    Set,
    /// `SortedMap[K, V]`
    SortedMap,
    /// `SortedSet[T]`
    SortedSet,
}

/// What a loop goes through, if a target can write it without the calls of `Iter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Walked {
    /// A range of whole numbers of this type.
    Range(Integer),
    /// An array.
    Array,
    /// A list.
    List,
    /// A queue.
    Queue,
    /// A map.
    Map,
    /// A set.
    Set,
    /// A sorted map.
    SortedMap,
    /// A sorted set.
    SortedSet,
}

impl Known {
    /// Whether an effect is `Fail[Never]`, whose handler nobody asks, because there is no value to fail
    /// with (EFF-54).
    #[must_use]
    pub fn never_fails(&self, effect: &Ty) -> bool {
        matches!(effect, Ty::Effect { id, arguments, .. }
            if Some(*id) == self.fail && matches!(arguments[..], [Ty::Never]))
    }

    /// Whether targets know this function, because it goes through a collection. A copy of it would
    /// be one that they do not know.
    pub(crate) fn is_loop(&self, function: ItemId) -> bool {
        let of_walks = self.walks.iter().flat_map(|walk| [walk.start, walk.next]);
        let others = [
            self.range_without_end,
            self.range_with_end,
            self.enumerate,
            self.zip,
        ];
        let mut all = of_walks.chain(others.into_iter().flatten());
        all.any(|known| known == function)
    }

    /// What a loop goes through that asks these two functions, if they are those of a collection of
    /// the library, and for a range, of whole numbers.
    #[must_use]
    pub fn walked(&self, start: &Used, next: &Used) -> Option<Walked> {
        let mut walks = self.walks.iter();
        let walk = walks
            .find(|walk| (walk.start, walk.next) == (start.function, next.function))
            .filter(|_| start.member.is_none() && next.member.is_none())?;
        Some(match walk.through {
            Collection::Range => {
                let types = (&start.types[..], &next.types[..]);
                let (&[Ty::Integer(integer)], &[Ty::Integer(same)]) = types else {
                    return None;
                };
                return (integer == same).then_some(Walked::Range(integer));
            }
            Collection::Array => Walked::Array,
            Collection::List => Walked::List,
            Collection::Queue => Walked::Queue,
            Collection::Map => Walked::Map,
            Collection::Set => Walked::Set,
            Collection::SortedMap => Walked::SortedMap,
            Collection::SortedSet => Walked::SortedSet,
        })
    }
}
