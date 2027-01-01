//! Options with an object, and arrays of objects, that runtime functions make.

use asterion_abi::Kind;
use asterion_runtime_objects::objects::Own;

#[cfg(test)]
use crate::arrays;

/// `Some(value)` for a value that is an object: the object itself.
#[must_use]
pub fn some_object(value: u64) -> u64 {
    value
}

/// `None`: zero, which is no object.
#[must_use]
pub fn none() -> u64 {
    0
}

/// A new array whose elements are these objects, which it takes over.
#[cfg(test)]
pub(crate) fn object_array(values: &[u64]) -> u64 {
    arrays::taking(values, Kind::Objects)
}

/// A new array of objects with room for this many, which the caller fills in.
pub(crate) fn object_array_length(length: u64) -> Own {
    Own::new(length, Kind::Objects)
}

#[cfg(test)]
mod tests {
    use asterion_abi::{LENGTH, SHAPE, Shape};
    use asterion_runtime_objects::{memory, objects};

    use asterion_runtime_objects::objects;

    use super::{none, object_array, some_object};
    use crate::text::base;

    // [TYP-30]
    #[test]
    fn an_option_of_an_object_is_the_object_or_zero() {
        let text = base::new("a");
        assert_eq!(some_object(text), text);
        assert_eq!(none(), 0);
        let array = object_array(&[text]);
        objects::release(array);
    }
}
