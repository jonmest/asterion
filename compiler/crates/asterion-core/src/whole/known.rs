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
    /// The trait `Ord`.
    pub ord: Option<ItemId>,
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
    /// `Map[K, V]`
    Map,
    /// `Set[T]`
    Set,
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
    /// A map.
    Map,
    /// A set.
    Set,
}

impl Known {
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
            Collection::Map => Walked::Map,
            Collection::Set => Walked::Set,
        })
    }
}
