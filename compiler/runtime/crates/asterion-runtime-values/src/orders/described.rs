//! Comparing and hashing values with parts, whose order the program describes (decision 0129).
//!
//! The description says of each part whether it is a number, a text, or has parts itself. So no code of the program
//! runs, which would have to be called for each of the keys that a map looks at.

use std::cmp::Ordering;

use asterion_abi::{
    LAST_ORDER_TAG, LENGTH, ORDER_OF_ARRAY, ORDER_OF_FLAT, ORDER_OF_FLAT2, ORDER_OF_PARTS,
    ORDER_OF_VARIANTS, Order, WITH_ORDER,
};
use asterion_runtime_objects::{memory, objects};

use crate::arrays;
use crate::maps::hashes;
use crate::orders::compares::{Compares, Double, Signed, Single, Texts, Unsigned};
use crate::orders::sorting;
use crate::orders::{Direction, Keyed};

/// The order that an object describes.
pub(crate) struct Described(u64);

/// The number of the variant of a value, or what kind of description an object is.
#[inline]
fn tag_of(object: u64) -> u64 {
    u64::from(objects::tag_of(object))
}

/// The order that an object describes, if it does.
#[inline]
pub(super) fn described(order: u64) -> Option<Described> {
    let tag = tag_of(order);
    let known = tag == u64::from(ORDER_OF_FLAT)
        || tag == u64::from(ORDER_OF_FLAT2)
        || (u64::from(ORDER_OF_PARTS)..=u64::from(ORDER_OF_ARRAY)).contains(&tag);
    known.then_some(Described(order))
}

/// The order that evidence for `Ord` has as its last field, if the runtime library can follow it.
#[inline]
pub(super) fn order_in(evidence: u64) -> Option<u64> {
    let shape = objects::shape_of(evidence)?;
    if u64::from(shape.tag) != u64::from(WITH_ORDER) {
        return None;
    }
    let last = shape.fields.checked_sub(1)?;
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

    fn sort_keys(&mut self, keys: &mut [Keyed]) {
        if tag_of(self.0) == u64::from(ORDER_OF_FLAT) {
            sorting::sort_keys_with_order(objects::field(self.0, 1), keys);
        } else {
            keys.sort_unstable_by(|left, right| self.order(left.key, right.key));
        }
    }

    fn sort(&mut self, words: &mut [u64], direction: Direction) {
        if tag_of(self.0) == u64::from(ORDER_OF_FLAT) {
            sorting::sort_with_order(objects::field(self.0, 1), words, direction);
        } else {
            sorting::sort_default(self, words, direction);
        }
    }

    fn places(&mut self, keys: &[u64], places: &mut [u64], direction: Direction) {
        if tag_of(self.0) == u64::from(ORDER_OF_FLAT) {
            sorting::places_with_order(objects::field(self.0, 1), keys, places, direction);
        } else {
            sorting::places_default(self, keys, places, direction);
        }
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

/// How many words the value that an order describes takes.
#[inline]
fn part_width(order: u64) -> u32 {
    if order > LAST_ORDER_TAG && tag_of(order) == u64::from(ORDER_OF_FLAT2) {
        2
    } else {
        1
    }
}

#[inline]
fn compare_flat2(order: u64, left: (u64, u64), right: (u64, u64)) -> Ordering {
    let first = compare_part(objects::field(order, 1), left.0, right.0);
    if first != Ordering::Equal {
        return first;
    }
    compare_part(objects::field(order, 2), left.1, right.1)
}

#[inline]
fn is_same_flat2(order: u64, left: (u64, u64), right: (u64, u64)) -> bool {
    is_same_part(objects::field(order, 1), left.0, right.0)
        && is_same_part(objects::field(order, 2), left.1, right.1)
}

#[inline]
fn hash_flat2(order: u64, value: (u64, u64)) -> u64 {
    let start = objects::field(order, 0);
    let first = hash_part(objects::field(order, 1), value.0);
    let second = hash_part(objects::field(order, 2), value.1);
    if start == 0 {
        hashes::both(first, second)
    } else {
        hashes::both(hashes::both(start, first), second)
    }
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

/// The orders of the parts that a description has, each with the word where its part is and how many words it has.
#[inline]
fn parts(order: u64) -> impl Iterator<Item = (u32, u32, u64)> {
    let count = objects::field_count(order).saturating_sub(1);
    let mut offset = 0u32;
    (0..count).map(move |at| {
        let part = objects::field(order, at + 1);
        let width = part_width(part);
        let found = (offset, width, part);
        offset = offset.saturating_add(width);
        found
    })
}

fn compare(order: u64, left: u64, right: u64) -> Ordering {
    let kind = tag_of(order);
    if kind == u64::from(ORDER_OF_FLAT) {
        return compare_part(objects::field(order, 1), left, right);
    }
    if kind == u64::from(ORDER_OF_FLAT2) {
        return compare_flat2(order, (left, 0), (right, 0));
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
    for (at, width, part) in parts(parts_of(order, left)) {
        let found = if width == 2 {
            compare_flat2(
                part,
                (
                    objects::field(left, at),
                    objects::field(left, at.saturating_add(1)),
                ),
                (
                    objects::field(right, at),
                    objects::field(right, at.saturating_add(1)),
                ),
            )
        } else {
            compare_part(part, objects::field(left, at), objects::field(right, at))
        };
        if found != Ordering::Equal {
            return found;
        }
    }
    Ordering::Equal
}

/// The first elements that differ decide. An array comes before all longer ones that start with it.
fn compare_arrays(element: u64, left: u64, right: u64) -> Ordering {
    let (left, right) = (arrays::wide_words(left), arrays::wide_words(right));
    let width = usize::try_from(part_width(element)).unwrap_or(1);
    let left_elements = left.chunks(width);
    let right_elements = right.chunks(width);
    for (left, right) in left_elements.zip(right_elements) {
        let found = if width == 2 {
            compare_flat2(
                element,
                (
                    left.first().copied().unwrap_or(0),
                    left.get(1).copied().unwrap_or(0),
                ),
                (
                    right.first().copied().unwrap_or(0),
                    right.get(1).copied().unwrap_or(0),
                ),
            )
        } else {
            compare_part(
                element,
                left.first().copied().unwrap_or(0),
                right.first().copied().unwrap_or(0),
            )
        };
        if found != Ordering::Equal {
            return found;
        }
    }
    (left.len() / width).cmp(&(right.len() / width))
}

fn is_same(order: u64, left: u64, right: u64) -> bool {
    let kind = tag_of(order);
    if kind == u64::from(ORDER_OF_FLAT) {
        return is_same_part(objects::field(order, 1), left, right);
    }
    if kind == u64::from(ORDER_OF_FLAT2) {
        return is_same_flat2(order, (left, 0), (right, 0));
    }
    if kind == u64::from(ORDER_OF_ARRAY) {
        let element = objects::field(order, 0);
        let (left, right) = (arrays::wide_words(left), arrays::wide_words(right));
        let width = usize::try_from(part_width(element)).unwrap_or(1);
        let mut pairs = left.chunks(width).zip(right.chunks(width));
        let same = |left: &[u64], right: &[u64]| {
            if width == 2 {
                is_same_flat2(
                    element,
                    (
                        left.first().copied().unwrap_or(0),
                        left.get(1).copied().unwrap_or(0),
                    ),
                    (
                        right.first().copied().unwrap_or(0),
                        right.get(1).copied().unwrap_or(0),
                    ),
                )
            } else {
                is_same_part(
                    element,
                    left.first().copied().unwrap_or(0),
                    right.first().copied().unwrap_or(0),
                )
            }
        };
        return left.len() == right.len() && pairs.all(|(left, right)| same(left, right));
    }
    if kind == u64::from(ORDER_OF_VARIANTS) && tag_of(left) != tag_of(right) {
        return false;
    }
    parts(parts_of(order, left))
        .into_iter()
        .all(|(at, width, part)| {
            if width == 2 {
                is_same_flat2(
                    part,
                    (
                        objects::field(left, at),
                        objects::field(left, at.saturating_add(1)),
                    ),
                    (
                        objects::field(right, at),
                        objects::field(right, at.saturating_add(1)),
                    ),
                )
            } else {
                is_same_part(part, objects::field(left, at), objects::field(right, at))
            }
        })
}

/// The hash that `deriving (Ord)` and the library write for the type. Code of the program can have hashed a key of
/// the same map before.
fn hash(order: u64, value: u64) -> u64 {
    let kind = tag_of(order);
    if kind == u64::from(ORDER_OF_FLAT) {
        let start = objects::field(order, 0);
        let part = hash_part(objects::field(order, 1), value);
        return if start == 0 {
            part
        } else {
            hashes::both(start, part)
        };
    }
    if kind == u64::from(ORDER_OF_FLAT2) {
        return hash_flat2(order, (value, 0));
    }
    if kind == u64::from(ORDER_OF_ARRAY) {
        let element = objects::field(order, 0);
        let length = hashes::word(memory::read(value, LENGTH));
        let width = usize::try_from(part_width(element)).unwrap_or(1);
        let parts = arrays::wide_words(value).chunks(width);
        return parts.fold(length, |all, part| {
            let one = if width == 2 {
                hash_flat2(
                    element,
                    (
                        part.first().copied().unwrap_or(0),
                        part.get(1).copied().unwrap_or(0),
                    ),
                )
            } else {
                hash_part(element, part.first().copied().unwrap_or(0))
            };
            hashes::both(all, one)
        });
    }
    let order = parts_of(order, value);
    let start = objects::field(order, 0);
    let mut all = None;
    for (at, width, part) in parts(order) {
        let one = if width == 2 {
            hash_flat2(
                part,
                (
                    objects::field(value, at),
                    objects::field(value, at.saturating_add(1)),
                ),
            )
        } else {
            hash_part(part, objects::field(value, at))
        };
        all = Some(match all {
            Some(before) => hashes::both(before, one),
            None if start == 0 => one,
            None => hashes::both(start, one),
        });
    }
    all.unwrap_or_else(|| hashes::both(start, start))
}

#[cfg(test)]
mod tests {
    use asterion_abi::{
        Kind, ORDER_ITSELF, ORDER_OF_ARRAY, ORDER_OF_FLAT, ORDER_OF_PARTS, ORDER_OF_VARIANTS, Order,
    };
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
        let flat = description(ORDER_OF_FLAT, &[1, number]);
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
    fn a_flat_record_of_two_words_is_part_of_an_object_and_of_an_array() {
        let (signed, unsigned) = (tag(Order::Signed), tag(Order::Unsigned));
        let packet = description(asterion_abi::ORDER_OF_FLAT2, &[1, signed, unsigned]);
        let outer = description(ORDER_OF_PARTS, &[1, packet, signed]);
        let line = |work: i64, value: u64, weight: i64| {
            values::fields(0, &[work.cast_unsigned(), value, weight.cast_unsigned()], 0)
        };
        let all = [
            line(-1, 0, 0),
            line(0, 0, 0),
            line(0, 1, 0),
            line(1, 0, 0),
            line(1, 2, 0),
            line(1, 2, 1),
        ];
        let mut described_outer = described(outer).unwrap();
        for (at, left) in all.iter().enumerate() {
            for (other, right) in all.iter().enumerate() {
                assert_eq!(described_outer.order(*left, *right), at.cmp(&other));
                assert!(described_outer.is_same(*left, *right) == (at == other));
                assert_eq!(
                    described_outer.hash(*left) == described_outer.hash(*right),
                    at == other
                );
            }
        }
        let packet_hash = |work: i64, value: u64| {
            hashes::both(
                hashes::both(1, hashes::word(work.cast_unsigned())),
                hashes::word(value),
            )
        };
        let expected = hashes::both(hashes::both(1, packet_hash(1, 2)), hashes::word(1));
        assert_eq!(described_outer.hash(all[5]), expected);

        let elements = description(ORDER_OF_ARRAY, &[packet]);
        let arrays = [
            arrays::from_words([]),
            arrays::from_words([[0, 0]]),
            arrays::from_words([[0, 1]]),
            arrays::from_words([[1, 0]]),
            arrays::from_words([[1, 0], [0, 0]]),
        ];
        let mut described_arrays = described(elements).unwrap();
        for (at, left) in arrays.iter().enumerate() {
            for (other, right) in arrays.iter().enumerate() {
                assert_eq!(described_arrays.order(*left, *right), at.cmp(&other));
                assert!(described_arrays.is_same(*left, *right) == (at == other));
                assert_eq!(
                    described_arrays.hash(*left) == described_arrays.hash(*right),
                    at == other
                );
            }
        }
        for array in arrays {
            objects::release(array);
        }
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

    // [TYP-25]
    #[test]
    fn a_flat_order_sorts_and_places_with_the_order_of_its_part() {
        let number = tag(Order::Signed);
        let flat = description(ORDER_OF_FLAT, &[1, number]);
        let words = [3_i64, -2, 1, 0, 3].map(i64::cast_unsigned);
        let array = arrays::new(&words, Kind::Numbers);
        let sorted = arrays::sort_by(array, flat, 0, ORDER_ITSELF << 16);
        assert_eq!(sorted.status, 0);
        let back = [-2_i64, 0, 1, 3, 3].map(i64::cast_unsigned);
        let wanted: Vec<u64> = back.to_vec();
        assert_eq!(arrays::words(sorted.value), wanted.as_slice());
        assert_eq!(arrays::words(array), words);
        objects::release(sorted.value);
        objects::release(array);
    }

    // [TYP-60]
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
