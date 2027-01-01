//! Objects of the shapes that the system effects of the program answer with.

use asterion_abi::{Kind, Shape};
use asterion_runtime_objects::objects::Own;
use asterion_runtime_objects::{memory, objects};

use crate::arrays;

/// A record or variant with fields at a variant position. `mask` has bit `i` set for each
/// field that holds an object.
#[must_use]
pub fn fields(tag: u16, values: &[u64], mask: u64) -> u64 {
    let count = u32::try_from(values.len()).unwrap_or(u32::MAX);
    let object = objects::allocate(asterion_abi::allocation_bytes(count));
    let shape = Shape {
        kind: Kind::Fields,
        tag,
        fields: count,
    };
    objects::write_header(object, shape, mask);
    for (position, value) in values.iter().enumerate() {
        if let Ok(position) = u32::try_from(position) {
            memory::write(object, objects::field_offset(position), *value);
        }
    }
    object
}

/// An array whose elements are the objects in `values`, which it takes over.
#[must_use]
pub fn object_array(values: &[u64]) -> u64 {
    arrays::taking(values, Kind::Objects)
}

/// An array of objects with room for `length` elements, which `fill` writes into. The objects in it
/// are its references.
#[must_use]
pub fn object_array_filled(length: usize, fill: impl FnOnce(&mut [u64])) -> u64 {
    let count = u64::try_from(length).unwrap_or(u64::MAX);
    let mut array = Own::new(count, Kind::Objects);
    fill(array.words());
    array.done()
}

/// The variant of an object, by its place in the declaration of its type.
#[must_use]
pub fn tag(object: u64) -> u16 {
    objects::tag_of(object)
}

#[cfg(test)]
mod tests {
    use asterion_abi::{Kind, SHAPE, Shape};
    use asterion_runtime_objects::{memory, objects};

    use super::{fields, object_array, object_array_filled};
    use crate::text;

    #[test]
    fn a_variant_holds_its_fields_and_lets_them_go() {
        let text = text::new("a");
        let some = fields(0, &[text], 1);
        assert_eq!(objects::field_count(some), 1);
        assert_eq!(objects::field(some, 0), text);
        objects::release(some);
        let none = fields(1, &[], 0);
        assert_eq!(objects::field_count(none), 0);
        objects::release(none);
    }

    #[test]
    fn an_object_array_holds_its_elements() {
        let first = text::new("a");
        let second = text::new("b");
        let array = object_array(&[first, second]);
        assert_eq!(objects::field_count(array), 2);
        assert_eq!(objects::element(array, 0), first);
        assert_eq!(objects::element(array, 1), second);
        let shape = Shape::from_legacy(memory::read(array, SHAPE));
        assert_eq!(shape.map(|shape| shape.kind), Some(Kind::Objects));
        objects::release(array);
        let third = text::new("c");
        let fourth = text::new("d");
        let filled = object_array_filled(2, |words| {
            for (place, word) in words.iter_mut().zip([third, fourth]) {
                *place = word;
            }
        });
        assert_eq!(objects::field_count(filled), 2);
        assert_eq!(objects::element(filled, 0), third);
        assert_eq!(objects::element(filled, 1), fourth);
        objects::release(filled);
    }
}

/// The tests of counts that tasks share, which make objects with fields.
#[cfg(test)]
mod shared {
    use asterion_abi::HANDLERS;
    use asterion_runtime_objects::objects::{count, release, retain, share};

    use crate::{text, values};

    // [EFF-32]
    #[test]
    fn a_shared_object_and_what_it_holds_count_atomically() {
        let held = text::new("a");
        retain(held);
        let holder = values::fields(0, &[held], 1);
        share(holder);
        assert_eq!(count(holder), -1);
        assert_eq!(count(held), -2);
        retain(holder);
        assert_eq!(count(holder), -2);
        release(holder);
        release(holder);
        assert_eq!(count(held), -1);
        release(held);
    }

    // [EFF-32]
    #[test]
    fn marking_stops_at_objects_that_are_shared_already() {
        let held = text::new("a");
        share(held);
        let holder = values::fields(0, &[held], 1);
        share(holder);
        assert_eq!(count(held), -1);
        release(holder);
    }

    // [EFF-32]
    #[test]
    fn sharing_and_letting_go_reach_more_objects_than_fit_on_the_stack() {
        let held: Vec<u64> = (0..40).map(|_| text::new("a")).collect();
        for object in &held {
            retain(*object);
        }
        let holder = values::fields(0, &held, (1 << 40) - 1);
        share(holder);
        assert!(held.iter().all(|object| count(*object) == -2));
        release(holder);
        assert!(held.iter().all(|object| count(*object) == -1));
        for object in held {
            release(object);
        }
    }

    // [EFF-32]
    #[test]
    fn sharing_handlers_reaches_those_around_them_that_are_not_counted() {
        let around = values::fields(HANDLERS, &[0], 0);
        let handlers = values::fields(HANDLERS, &[around], 0);
        share(handlers);
        assert_eq!((count(handlers), count(around)), (-1, -1));
        release(handlers);
        assert_eq!(count(around), -1);
        release(around);
    }
}
