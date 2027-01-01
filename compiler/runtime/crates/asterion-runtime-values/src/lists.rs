//! Lists, which are objects of the variants of `List` in the prelude: a link with an element and
//! the rest of the list, or the empty list.

use asterion_abi::{Kind, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};

use crate::arrays;

/// An array with the elements of a list, whose links are the variant at position `link`.
#[must_use]
pub fn to_array(list: u64, link: u64, objects: u64) -> u64 {
    let mut elements = Vec::new();
    let mut rest = list;
    while Shape::tag_of(memory::read(rest, SHAPE)) == link {
        elements.push(objects::field(rest, 0));
        rest = objects::field(rest, 1);
    }
    let kind = if objects == 0 {
        Kind::Numbers
    } else {
        Kind::Objects
    };
    arrays::new(&elements, kind)
}

/// An array of pairs of words from a list whose links have two words for the element and the
/// rest after them.
#[must_use]
pub fn to_array_wide(list: u64, link: u64) -> u64 {
    let mut pairs = Vec::new();
    let mut rest = list;
    while Shape::tag_of(memory::read(rest, SHAPE)) == link {
        pairs.push([objects::field(rest, 0), objects::field(rest, 1)]);
        rest = objects::field(rest, 2);
    }
    arrays::from_words(pairs)
}

#[cfg(test)]
mod tests {
    use asterion_abi::{COUNT, FIELDS, Kind, MASK, SHAPE, Shape};
    use asterion_runtime_objects::{memory, objects};

    use super::to_array;
    use crate::arrays;

    fn variant(tag: u16, fields: &[u64]) -> u64 {
        let count = u32::try_from(fields.len()).unwrap_or_default();
        let object = objects::allocate(u64::from(objects::field_offset(count).unsigned_abs()));
        let shape = Shape {
            kind: Kind::Fields,
            tag,
            fields: count,
        };
        memory::write(object, COUNT, 1);
        memory::write(object, SHAPE, shape.word());
        memory::write(object, MASK, if fields.len() == 2 { 2 } else { 0 });
        for (position, field) in (0..).zip(fields) {
            memory::write(object, FIELDS + position * 8, *field);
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
}
