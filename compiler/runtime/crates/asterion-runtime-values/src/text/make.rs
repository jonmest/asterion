//! Options, arrays of objects, and other objects that runtime functions make.

use asterion_abi::{COUNT, Kind, MASK, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};

/// An object with fields, its shape, and the mask of fields that hold objects.
fn object(tag: u16, values: &[u64], mask: u64) -> u64 {
    let fields = u32::try_from(values.len()).unwrap_or(0);
    let end = objects::field_offset(fields);
    let bytes = u64::try_from(end).unwrap_or(24);
    let object = objects::allocate(bytes);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Fields,
        tag,
        fields,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, mask);
    for (position, value) in values.iter().enumerate() {
        if let Ok(position) = u32::try_from(position) {
            memory::write(object, objects::field_offset(position), *value);
        }
    }
    object
}

/// `Some(value)` for a value that is a number.
pub(crate) fn some_number(value: u64) -> u64 {
    object(0, &[value], 0)
}

/// `Some(value)` for a value that is an object.
#[must_use]
pub fn some_object(value: u64) -> u64 {
    object(0, &[value], 1)
}

/// `None`.
#[must_use]
pub fn none() -> u64 {
    object(1, &[], 0)
}

/// A new array whose elements are these objects, which it takes over.
#[cfg(test)]
pub(crate) fn object_array(values: &[u64]) -> u64 {
    let length = u64::try_from(values.len()).unwrap_or(u64::MAX);
    let array = objects::new_array(length, Kind::Objects);
    for (position, value) in values.iter().enumerate() {
        if let Ok(position) = u32::try_from(position) {
            memory::write(array, objects::field_offset(position), *value);
        }
    }
    array
}

/// A new array of objects with room for this many, which the caller fills in.
pub(crate) fn object_array_length(length: u64) -> u64 {
    objects::new_array(length, Kind::Objects)
}

#[cfg(test)]
mod tests {
    use asterion_abi::{LENGTH, SHAPE, Shape};
    use asterion_runtime_objects::{memory, objects};

    use super::{none, object_array, some_number, some_object};
    use crate::text::base;

    // [TYP-30]
    #[test]
    fn runtime_objects_have_the_shape_that_release_expects() {
        let some = some_number(7);
        let shape = Shape::from_word(memory::read(some, SHAPE));
        assert_eq!(shape.map(|shape| (shape.tag, shape.fields)), Some((0, 1)));
        assert_eq!(memory::read(some, objects::field_offset(0)), 7);
        objects::release(some);
        let none = none();
        let shape = Shape::from_word(memory::read(none, SHAPE));
        assert_eq!(shape.map(|shape| shape.tag), Some(1));
        objects::release(none);
        let text = base::new("a");
        let some_text = some_object(text);
        let array = object_array(&[some_text]);
        assert_eq!(memory::read(array, LENGTH), 1);
        objects::release(array);
    }
}
