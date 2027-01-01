//! Lists, which are objects of the variants of `List` in the prelude: a link with an element and
//! the rest of the list, or the empty list.

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};

/// How many links of a list whose rest is at field `rest` have the variant `link`.
fn list_length(list: u64, link: u64, rest: u32) -> u64 {
    let mut length: u64 = 0;
    let mut next = list;
    while u64::from(objects::tag_of(next)) == link {
        length = length.saturating_add(1);
        next = objects::field(next, rest);
    }
    length
}

/// An array with the elements of a list, whose links are the variant at position `link`.
#[must_use]
pub fn to_array(list: u64, link: u64, objects: u64) -> u64 {
    let kind = if objects == 0 {
        Kind::Numbers
    } else {
        Kind::Objects
    };
    let length = list_length(list, link, 1);
    let mut array = Own::new(length, kind);
    let mut rest = list;
    let mut position = 0;
    while u64::from(objects::tag_of(rest)) == link {
        let item = objects::field(rest, 0);
        if kind == Kind::Objects {
            objects::retain(item);
        }
        array.set(position, item);
        position = position.saturating_add(1);
        rest = objects::field(rest, 1);
    }
    array.done()
}

/// An array of pairs of words from a list whose links have two words for the element and the
/// rest after them.
#[must_use]
pub fn to_array_wide(list: u64, link: u64) -> u64 {
    let length = list_length(list, link, 2);
    let mut array = Own::new_words(length, Kind::Numbers, 2);
    let mut rest = list;
    let mut position = 0;
    while u64::from(objects::tag_of(rest)) == link {
        let pair = [objects::field(rest, 0), objects::field(rest, 1)];
        array.set_words(position, &pair);
        position = position.saturating_add(1);
        rest = objects::field(rest, 2);
    }
    array.done()
}

#[cfg(test)]
mod tests {
    use asterion_abi::allocation_bytes;
    use asterion_abi::{Kind, Shape};
    use asterion_runtime_objects::objects;

    use super::{to_array, to_array_wide};
    use crate::{arrays, text, values};

    fn variant(tag: u16, fields: &[u64]) -> u64 {
        let count = u32::try_from(fields.len()).unwrap_or_default();
        let object = objects::allocate(allocation_bytes(count));
        let shape = Shape {
            kind: Kind::Fields,
            tag,
            fields: count,
        };
        objects::write_header(object, shape, if fields.len() == 2 { 2 } else { 0 });
        for (position, field) in (0..).zip(fields) {
            objects::set_field(object, position, *field);
        }
        object
    }

    // [TYP-60]
    #[test]
    fn a_list_becomes_an_array_in_its_order() {
        let empty = variant(0, &[]);
        let list = variant(1, &[7, variant(1, &[8, empty])]);
        let array = to_array(list, 1, 0);
        assert_eq!(arrays::length(array), 2);
        assert_eq!(
            [arrays::element(array, 0), arrays::element(array, 1)],
            [7, 8]
        );
        objects::release(array);
        objects::release(list);
    }

    // [TYP-60]
    #[test]
    fn a_wide_list_becomes_an_array_of_pairs() {
        let empty = variant(0, &[]);
        let tail = values::fields(1, &[8, 9, empty], 0b100);
        let list = values::fields(1, &[7, 11, tail], 0b100);
        let array = to_array_wide(list, 1);
        assert_eq!(arrays::length(array), 2);
        assert_eq!(arrays::wide_words(array), [7, 11, 8, 9]);
        objects::release(array);
        objects::release(list);
    }

    // [TYP-60]
    #[test]
    fn a_list_of_objects_gives_the_array_its_own_references() {
        let item = text::new("a");
        let list = values::fields(1, &[item, variant(0, &[])], 0b11);
        let array = to_array(list, 1, 1);
        assert_eq!(objects::count(item), 2);
        objects::release(list);
        assert_eq!(objects::count(item), 1);
        objects::release(array);
    }
}
