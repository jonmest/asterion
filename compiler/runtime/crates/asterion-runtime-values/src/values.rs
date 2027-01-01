//! Objects of the shapes that the system effects of the program answer with.

use std::sync::atomic::{AtomicBool, Ordering};

use asterion_abi::{Kind, Shape};
use asterion_runtime_objects::{memory, objects};

use crate::arrays;

/// Whether compiled code is for a debugger, where every `Option` is an object of its own.
static OPTIONS_AS_OBJECTS: AtomicBool = AtomicBool::new(false);

/// Sets how compiled code represents an `Option` of an object: as an object of its own when the
/// program is for a debugger, and otherwise as its payload or zero.
pub fn set_options_as_objects(as_objects: bool) {
    OPTIONS_AS_OBJECTS.store(as_objects, Ordering::Relaxed);
}

fn options_as_objects() -> bool {
    OPTIONS_AS_OBJECTS.load(Ordering::Relaxed)
}

/// `Some(value)` for an `Option` of an object, taking over the reference to `value`.
#[must_use]
pub fn some_object(value: u64) -> u64 {
    some_object_as(value, options_as_objects())
}

/// `None` for an `Option` of an object.
#[must_use]
pub fn none_object() -> u64 {
    none_object_as(options_as_objects())
}

/// The object in an `Option` of an object, or `None`. It is borrowed from the option.
#[must_use]
pub fn object_in(option: u64) -> Option<u64> {
    object_in_as(option, options_as_objects())
}

fn some_object_as(value: u64, as_objects: bool) -> u64 {
    if as_objects {
        fields(0, &[value], 1)
    } else {
        value
    }
}

fn none_object_as(as_objects: bool) -> u64 {
    if as_objects { fields(1, &[], 0) } else { 0 }
}

fn object_in_as(option: u64, as_objects: bool) -> Option<u64> {
    if option == 0 {
        return None;
    }
    if as_objects {
        (tag(option) == 0).then(|| objects::field(option, 0))
    } else {
        Some(option)
    }
}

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

/// The variant of an object, by its place in the declaration of its type.
#[must_use]
pub fn tag(object: u64) -> u16 {
    objects::tag_of(object)
}

#[cfg(test)]
mod tests {
    use asterion_abi::{Kind, SHAPE, Shape};
    use asterion_runtime_objects::{memory, objects};

    use super::{fields, object_array};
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
    fn option_objects_have_the_shape_that_compiled_code_expects() {
        let text = text::new("a");
        let some = super::some_object_as(text, true);
        assert_eq!(super::object_in_as(some, true), Some(text));
        objects::release(some);
        let none = super::none_object_as(true);
        assert_eq!(super::object_in_as(none, true), None);
        objects::release(none);
        let text = text::new("b");
        let immediate = super::some_object_as(text, false);
        assert_eq!(immediate, text);
        assert_eq!(super::object_in_as(immediate, false), Some(text));
        assert_eq!(
            super::object_in_as(super::none_object_as(false), false),
            None
        );
        objects::release(text);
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
