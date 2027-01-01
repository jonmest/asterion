//! Comparing and hashing values with parts, whose order the program describes (decision 0129).
//!
//! The description says of each part whether it is a number, a text, or has parts itself. So no code of the program
//! runs, which would have to be called for each of the keys that a map looks at.

use std::cmp::Ordering;

use asterion_abi::{
    LAST_ORDER_TAG, LENGTH, ORDER_OF_ARRAY, ORDER_OF_FLAT, ORDER_OF_PARTS, ORDER_OF_VARIANTS,
    Order, SHAPE, Shape, WITH_ORDER,
};
use asterion_runtime_objects::{memory, objects};

use crate::arrays;
use crate::maps::hashes;
use crate::orders::compares::{Compares, Double, Signed, Single, Texts, Unsigned};

/// The order that an object describes.
pub(crate) struct Described(u64);

/// The number of the variant of a value, or what kind of description an object is.
#[inline]
fn tag_of(object: u64) -> u64 {
    Shape::tag_of(memory::read(object, SHAPE))
}

/// The order that an object describes, if it does.
#[inline]
pub(super) fn described(order: u64) -> Option<Described> {
    let tag = tag_of(order);
    let known = tag == u64::from(ORDER_OF_FLAT)
        || (u64::from(ORDER_OF_PARTS)..=u64::from(ORDER_OF_ARRAY)).contains(&tag);
    known.then_some(Described(order))
}

/// The order that evidence for `Ord` has as its last field, if the runtime library can follow it.
#[inline]
pub(super) fn order_in(evidence: u64) -> Option<u64> {
    if tag_of(evidence) != u64::from(WITH_ORDER) {
        return None;
    }
    let last = objects::field_count(evidence).checked_sub(1)?;
    Some(objects::field(evidence, last))
}

impl Compares for Described {
    fn order(&mut self, left: u64, right: u64) -> Ordering {
        compare(self.0, left, right)
    }

    fn hash(&mut self, value: u64) -> u64 {
        hash(self.0, value)
    }

    fn is_same(&mut self, left: u64, right: u64) -> bool {
        left == right || is_same(self.0, left, right)
    }
}

/// Does something with the parts of two values, or with those of one: `$known` with an order that is a tag, and
/// `$inside` with one that is an object.
macro_rules! by_order {
    ($order:expr, $known:ident => $does:expr, $inside:expr) => {
        if $order > LAST_ORDER_TAG {
            $inside
        } else {
            match Order::from_tag($order) {
                Order::Signed => {
                    let mut $known = Signed;
                    $does
                }
                // No description has a part that would have to be called.
                Order::Unsigned | Order::Called => {
                    let mut $known = Unsigned;
                    $does
                }
                Order::Double => {
                    let mut $known = Double;
                    $does
                }
                Order::Single => {
                    let mut $known = Single;
                    $does
                }
                Order::Text => {
                    let mut $known = Texts;
                    $does
                }
            }
        }
    };
}

/// The order of two parts.
#[inline]
fn compare_part(order: u64, left: u64, right: u64) -> Ordering {
    by_order!(order, known => known.order(left, right), compare(order, left, right))
}

#[inline]
fn is_same_part(order: u64, left: u64, right: u64) -> bool {
    by_order!(order, known => known.is_same(left, right), is_same(order, left, right))
}

#[inline]
fn hash_part(order: u64, value: u64) -> u64 {
    by_order!(order, known => known.hash(value), hash(order, value))
}

/// The description of the parts of a value: for a type with variants, that of its variant.
#[inline]
fn parts_of(order: u64, value: u64) -> u64 {
    if tag_of(order) == u64::from(ORDER_OF_VARIANTS) {
        let variant = u32::try_from(tag_of(value)).unwrap_or(0);
        return objects::field(order, variant);
    }
    order
}

/// The orders of the parts that a description has, each with the position of its part.
#[inline]
fn parts(order: u64) -> impl Iterator<Item = (u32, u64)> {
    let count = objects::field_count(order).saturating_sub(1);
    (0..count).map(move |at| (at, objects::field(order, at + 1)))
}

fn compare(order: u64, left: u64, right: u64) -> Ordering {
    let kind = tag_of(order);
    if kind == u64::from(ORDER_OF_FLAT) {
        return compare_part(objects::field(order, 1), left, right);
    }
    if kind == u64::from(ORDER_OF_ARRAY) {
        return compare_arrays(objects::field(order, 0), left, right);
    }
    if kind == u64::from(ORDER_OF_VARIANTS) {
        let variants = tag_of(left).cmp(&tag_of(right));
        if variants != Ordering::Equal {
            return variants;
        }
    }
    for (at, part) in parts(parts_of(order, left)) {
        let found = compare_part(part, objects::field(left, at), objects::field(right, at));
        if found != Ordering::Equal {
            return found;
        }
    }
    Ordering::Equal
}

/// The first elements that differ decide. An array comes before all longer ones that start with it.
fn compare_arrays(element: u64, left: u64, right: u64) -> Ordering {
    let (left, right) = (arrays::words(left), arrays::words(right));
    for (left, right) in left.iter().zip(right) {
        let found = compare_part(element, *left, *right);
        if found != Ordering::Equal {
            return found;
        }
    }
    left.len().cmp(&right.len())
}

fn is_same(order: u64, left: u64, right: u64) -> bool {
    let kind = tag_of(order);
    if kind == u64::from(ORDER_OF_FLAT) {
        return is_same_part(objects::field(order, 1), left, right);
    }
    if kind == u64::from(ORDER_OF_ARRAY) {
        let element = objects::field(order, 0);
        let (left, right) = (arrays::words(left), arrays::words(right));
        let mut pairs = left.iter().zip(right);
        return left.len() == right.len()
            && pairs.all(|(left, right)| is_same_part(element, *left, *right));
    }
    if kind == u64::from(ORDER_OF_VARIANTS) && tag_of(left) != tag_of(right) {
        return false;
    }
    parts(parts_of(order, left))
        .all(|(at, part)| is_same_part(part, objects::field(left, at), objects::field(right, at)))
}

/// The hash that `deriving (Ord)` and the library write for the type. Code of the program can have hashed a key of
/// the same map before.
fn hash(order: u64, value: u64) -> u64 {
    if tag_of(order) == u64::from(ORDER_OF_FLAT) {
        let start = objects::field(order, 0);
        let part = hash_part(objects::field(order, 1), value);
        return if start == 0 {
            part
        } else {
            hashes::both(start, part)
        };
    }
    if tag_of(order) == u64::from(ORDER_OF_ARRAY) {
        let element = objects::field(order, 0);
        let length = hashes::word(memory::read(value, LENGTH));
        let parts = arrays::words(value).iter();
        return parts.fold(length, |all, part| {
            hashes::both(all, hash_part(element, *part))
        });
    }
    let order = parts_of(order, value);
    let start = objects::field(order, 0);
    let mut all = None;
    for (at, part) in parts(order) {
        let part = hash_part(part, objects::field(value, at));
        all = Some(match all {
            Some(before) => hashes::both(before, part),
            None if start == 0 => part,
            None => hashes::both(start, part),
        });
    }
    all.unwrap_or_else(|| hashes::both(start, start))
}

#[cfg(test)]
mod tests {
    use asterion_abi::{Kind, ORDER_OF_ARRAY, ORDER_OF_PARTS, ORDER_OF_VARIANTS, Order};
    use asterion_runtime_objects::objects;

    use super::{Described, described, order_in};
    use crate::maps::hashes;
    use crate::orders::Compares;
    use crate::{arrays, text, values};

    fn tag(order: Order) -> u64 {
        u64::from(order.tag())
    }

    /// A description with orders that are tags, or with one other description at the end.
    fn description(kind: u16, fields: &[u64]) -> u64 {
        let mask = fields
            .iter()
            .enumerate()
            .filter(|(_, field)| **field > 1000);
        let mask = mask.fold(0, |mask, (at, _)| mask | 1 << at);
        values::fields(kind, fields, mask)
    }

    fn double(number: f64) -> u64 {
        number.to_bits()
    }

    fn single(number: f32) -> u64 {
        u64::from(number.to_bits())
    }

    /// Checks that the values come in this order, that each is the same as itself, and that no two have one hash.
    fn check(order: &mut Described, values: &[u64]) {
        for (at, left) in values.iter().enumerate() {
            for (other, right) in values.iter().enumerate() {
                assert_eq!(order.order(*left, *right), at.cmp(&other), "{at}, {other}");
                assert_eq!(order.is_same(*left, *right), at == other);
                let is_one = order.hash(*left) == order.hash(*right);
                assert_eq!(is_one, at == other, "{at}, {other}");
            }
        }
    }

    // [TYP-25]
    #[test]
    fn a_flat_record_is_compared_and_hashed_as_its_word() {
        let number = tag(Order::Signed);
        let flat = description(asterion_abi::ORDER_OF_FLAT, &[1, number]);
        let all = [(-2_i64).cast_unsigned(), 0, 1, 5];
        check(&mut described(flat).unwrap(), &all);
        let word = |value: i64| hashes::word(value.cast_unsigned());
        assert_eq!(
            described(flat).unwrap().hash(all[3]),
            hashes::both(1, word(5))
        );
    }

    // [TYP-25]
    #[test]
    fn records_are_compared_by_their_parts_one_after_the_other() {
        let parts = [Order::Signed, Order::Text, Order::Double, Order::Single].map(tag);
        let order = description(ORDER_OF_PARTS, &[&[1], &parts[..]].concat());
        let record = |number: i64, name: &str, long: f64, short: f32| {
            let fields = [
                number.cast_unsigned(),
                text::new(name),
                double(long),
                single(short),
            ];
            values::fields(0, &fields, 0b10)
        };
        let all = [
            record(-1, "b", 5.0, 5.0),
            record(0, "", 0.0, 0.0),
            record(0, "a", -1.5, 0.0),
            record(0, "a", 1.5, -2.0),
            record(0, "a", 1.5, 1.0),
            record(0, "a", f64::NAN, 1.0),
            record(0, "a", f64::NAN, f32::NAN),
            record(0, "ab", 0.0, 0.0),
        ];
        let mut order = described(order).unwrap();
        check(&mut order, &all);
        // Equal ones that are other objects, one with the other zero.
        let zero = record(0, "", -0.0, -0.0);
        assert!(order.is_same(all[1], zero));
        assert_eq!(order.hash(all[1]), order.hash(zero));
    }

    // [TYP-25]
    #[test]
    fn variants_come_in_the_order_of_their_positions() {
        let (number, text) = (tag(Order::Unsigned), tag(Order::Text));
        let empty = description(ORDER_OF_PARTS, &[1]);
        let one = description(ORDER_OF_PARTS, &[2, number]);
        let two = description(ORDER_OF_PARTS, &[3, text, number]);
        let order = description(ORDER_OF_VARIANTS, &[empty, one, two]);
        let all = [
            values::fields(0, &[], 0),
            values::fields(1, &[1], 0),
            values::fields(1, &[2], 0),
            values::fields(2, &[text::new("a"), 0], 1),
            values::fields(2, &[text::new("a"), 1], 1),
        ];
        check(&mut described(order).unwrap(), &all);
    }

    // [TYP-25]
    #[test]
    fn arrays_inside_of_records_are_compared_by_their_elements() {
        let pair = description(
            ORDER_OF_PARTS,
            &[0, tag(Order::Signed), tag(Order::Unsigned)],
        );
        let array = description(ORDER_OF_ARRAY, &[pair]);
        let order = description(ORDER_OF_PARTS, &[1, array]);
        let record = |pairs: &[[u64; 2]]| {
            let pairs: Vec<u64> = pairs
                .iter()
                .map(|pair| values::fields(0, pair, 0))
                .collect();
            values::fields(0, &[arrays::new(&pairs, Kind::Objects)], 1)
        };
        let all = [
            record(&[]),
            record(&[[0, 0]]),
            record(&[[0, 0], [0, 0]]),
            record(&[[0, 1]]),
            record(&[[1, 0]]),
        ];
        check(&mut described(order).unwrap(), &all);
    }

    // [TYP-91]
    #[test]
    fn the_hash_is_the_one_that_deriving_writes() {
        let (number, text) = (tag(Order::Signed), tag(Order::Text));
        let (word, name) = (hashes::word(7), hashes::text(b"tea"));
        let value = values::fields(0, &[7, text::new("tea")], 0b10);
        let hash = |start: u64, parts: &[u64], value: u64| {
            let order = description(ORDER_OF_PARTS, &[&[start], parts].concat());
            described(order).unwrap().hash(value)
        };
        // Of a tuple, of a record, and of a variant without fields.
        assert_eq!(hash(0, &[number, text], value), hashes::both(word, name));
        let record = hashes::both(hashes::both(1, word), name);
        assert_eq!(hash(1, &[number, text], value), record);
        assert_eq!(hash(4, &[], value), hashes::both(4, 4));
        let array = arrays::new(&[7, 7], Kind::Numbers);
        let order = description(ORDER_OF_ARRAY, &[number]);
        let elements = hashes::both(hashes::both(hashes::word(2), word), word);
        assert_eq!(described(order).unwrap().hash(array), elements);
    }

    // [TYP-91]
    #[test]
    fn evidence_without_an_order_has_none() {
        let evidence = values::fields(0, &[1, 2, 3], 0);
        assert_eq!(order_in(evidence), None);
        assert!(described(evidence).is_none());
        let with_order = values::fields(asterion_abi::WITH_ORDER, &[1, 2, 3], 0);
        assert_eq!(order_in(with_order), Some(3));
        objects::release(evidence);
        objects::release(with_order);
    }
}
