//! Lists, which are objects of the variants of `List` in the prelude: a link with an element and
//! the rest of the list, or the empty list.

use asterion_abi::Kind;
use asterion_runtime_objects::objects;

use crate::arrays;

/// An array with the elements of a list, whose links are the variant at position `link`.
#[must_use]
pub fn to_array(list: u64, link: u64, objects: u64) -> u64 {
    let mut elements = Vec::new();
    let mut rest = list;
    while u64::from(objects::tag_of(rest)) == link {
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
    while u64::from(objects::tag_of(rest)) == link {
        pairs.push([objects::field(rest, 0), objects::field(rest, 1)]);
        rest = objects::field(rest, 2);
    }
    arrays::from_words(pairs)
}

#[cfg(test)]
mod tests {
    use asterion_abi::allocation_bytes;
    use asterion_abi::{Kind, Shape};
    use asterion_runtime_objects::objects;

    use super::to_array;
    use crate::arrays;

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
}
