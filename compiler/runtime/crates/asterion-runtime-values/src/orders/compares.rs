//! The ways in which two values are compared, and which one a closure stands for.

use std::cmp::Ordering;
use std::mem;

use asterion_abi::{FIELDS, Order, SHAPE, Shape};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{entries, memory, objects};

use crate::orders::merge;
use crate::text;

/// The function of a closure without effects, with the closure, its handlers, and two arguments.
type Compare = extern "C" fn(u64, u64, u64, u64) -> Pair;

/// The same for a function of an implementation of `Ord`, with the evidence before the two arguments.
type Member = extern "C" fn(u64, u64, u64, u64, u64) -> Pair;

/// The way in which values are sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    /// From the smallest to the largest.
    Ascending,
    /// From the largest to the smallest.
    Descending,
}

/// How two values are compared.
pub(crate) trait Compares {
    /// The order of two values.
    fn order(&mut self, left: u64, right: u64) -> Ordering;

    /// Sorts words from the smallest to the largest. Equal ones keep their order.
    fn sort(&mut self, words: &mut [u64]) {
        words.sort_by(|left, right| self.order(*left, *right));
    }

    /// The positions of the keys in the order of the keys. Equal ones keep their order.
    fn places(&mut self, keys: &[u64], direction: Direction) -> Vec<u64> {
        let mut pairs: Vec<(u64, u64)> = keys.iter().copied().zip(0..).collect();
        match direction {
            Direction::Ascending => pairs.sort_by(|left, right| self.order(left.0, right.0)),
            Direction::Descending => pairs.sort_by(|left, right| self.order(right.0, left.0)),
        }
        pairs.into_iter().map(|(_, place)| place).collect()
    }

    /// The stop signal of the function if it panicked inside `catch_panic` or a request. The orders after
    /// that mean nothing.
    fn stopped(&self) -> Option<Pair> {
        None
    }
}

/// Numbers whose words are compared as signed ones.
struct Signed;

/// Numbers whose words are compared as they are, characters, and `Bool`.
struct Unsigned;

/// `f64`, in the order in which `NaN` is the largest and both zeros are equal (TYP-47).
struct Double;

/// Texts, by their bytes, which is the order of their characters (TYP-49).
struct Texts;

/// A function of the program.
struct Called {
    function: u64,
    /// The evidence for `Ord` that has the function, or 0 if it is a closure of its own.
    evidence: u64,
    /// The position of the variant `Greater`. `Equal` is the one before it.
    greater: u64,
    /// As `entries::keeping` has it, which would read the note again for each pair.
    own: entries::Noted,
    stopped: Option<Pair>,
}

impl Called {
    /// Calls it. A function without effects gets zero for its handlers.
    fn call(&self, left: u64, right: u64) -> Pair {
        let code = memory::read(self.function, FIELDS);
        if self.evidence == 0 {
            closure_code(code)(self.function, 0, left, right)
        } else {
            member_code(code)(self.function, 0, self.evidence, left, right)
        }
    }
}

impl Compares for Signed {
    fn order(&mut self, left: u64, right: u64) -> Ordering {
        left.cast_signed().cmp(&right.cast_signed())
    }
}

impl Compares for Unsigned {
    fn order(&mut self, left: u64, right: u64) -> Ordering {
        left.cmp(&right)
    }
}

impl Compares for Double {
    fn order(&mut self, left: u64, right: u64) -> Ordering {
        let (left, right) = (f64::from_bits(left), f64::from_bits(right));
        left.partial_cmp(&right)
            .unwrap_or_else(|| left.is_nan().cmp(&right.is_nan()))
    }
}

impl Compares for Texts {
    fn order(&mut self, left: u64, right: u64) -> Ordering {
        text::bytes(left).cmp(text::bytes(right))
    }
}

impl Compares for Called {
    fn order(&mut self, left: u64, right: u64) -> Ordering {
        if self.stopped.is_some() {
            return Ordering::Equal;
        }
        let ended = self.call(left, right);
        entries::note(self.own);
        if ended.status != 0 {
            self.stopped = Some(ended);
            return Ordering::Equal;
        }
        let order = ended.value;
        let tag = Shape::tag_of(memory::read(order, SHAPE));
        if objects::count(order) != 0 {
            objects::release(order);
        }
        tag.saturating_add(1).cmp(&self.greater)
    }

    // The sort of Rust stops the program if a function gives orders that do not fit together.
    fn sort(&mut self, words: &mut [u64]) {
        merge::sort(words, &mut |left, right| {
            self.order(left, right) == Ordering::Greater
        });
    }

    fn places(&mut self, keys: &[u64], direction: Direction) -> Vec<u64> {
        let key = |place: u64| {
            usize::try_from(place)
                .ok()
                .and_then(|place| keys.get(place))
        };
        let mut places: Vec<u64> = (0..).take(keys.len()).collect();
        merge::sort(&mut places, &mut |left, right| {
            let (Some(left), Some(right)) = (key(left), key(right)) else {
                return false;
            };
            match direction {
                Direction::Ascending => self.order(*left, *right) == Ordering::Greater,
                Direction::Descending => self.order(*right, *left) == Ordering::Greater,
            }
        });
        places
    }

    fn stopped(&self) -> Option<Pair> {
        self.stopped
    }
}

/// Something that is done with the order of a function.
pub(crate) trait WithOrder {
    /// The result.
    type Result;

    /// Does it.
    fn with(self, order: &mut impl Compares) -> Self::Result;
}

/// Does something with the order that `compare` gives. Bits 0 to 15 of `how` are the position of the variant
/// `Greater` of `Ordering`. If the bits above are 0, `compare` is a closure, and otherwise evidence for
/// `Ord`, with the closure of its function `compare` at this position, counted from 1.
pub(crate) fn with_order<W: WithOrder>(compare: u64, how: u64, does: W) -> W::Result {
    let position = u32::try_from(how >> 16).unwrap_or(0);
    let (function, evidence) = match position.checked_sub(1) {
        Some(position) => (objects::field(compare, position), compare),
        None => (compare, 0),
    };
    match Order::from_tag(Shape::tag_of(memory::read(function, SHAPE))) {
        Order::Signed => does.with(&mut Signed),
        Order::Unsigned => does.with(&mut Unsigned),
        Order::Double => does.with(&mut Double),
        Order::Text => does.with(&mut Texts),
        Order::Called => does.with(&mut Called {
            function,
            evidence,
            greater: how & 0xffff,
            own: entries::noted(),
            stopped: None,
        }),
    }
}

/// The function at the address of the code of a closure.
fn closure_code(code: u64) -> Compare {
    let pointer = memory::pointer::<u8>(code).cast_const();
    // SAFETY: compiled code put the address of a function into the closure, which takes the closure,
    // its handlers, and two values, and gives back a value and a stop signal, in the C calling
    // convention (`SystemV`).
    unsafe { mem::transmute::<*const u8, Compare>(pointer) }
}

/// The same for a function of an implementation, which gets the evidence for it before the values.
fn member_code(code: u64) -> Member {
    let pointer = memory::pointer::<u8>(code).cast_const();
    // SAFETY: as for `closure_code`, with one word more.
    unsafe { mem::transmute::<*const u8, Member>(pointer) }
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::{Compares, Double, Signed};

    // [TYP-47]
    #[test]
    fn floats_have_nan_at_the_end_and_equal_zeros() {
        let order = |left: f64, right: f64| Double.order(left.to_bits(), right.to_bits());
        assert_eq!(order(-0.0, 0.0), Ordering::Equal);
        assert_eq!(order(f64::NAN, f64::INFINITY), Ordering::Greater);
        assert_eq!(order(1.0, f64::NAN), Ordering::Less);
        assert_eq!(order(f64::NAN, -f64::NAN), Ordering::Equal);
        assert_eq!(Signed.order(u64::MAX, 0), Ordering::Less);
    }
}
