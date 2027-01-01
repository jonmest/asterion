//! Options with an object, and arrays of objects, that runtime functions make.

use asterion_abi::Kind;
use asterion_runtime_objects::objects::Own;

use crate::values;

#[cfg(test)]
use crate::arrays;

/// `Some(value)` for a value that is an object.
#[must_use]
pub fn some_object(value: u64) -> u64 {
    values::some_object(value)
}

/// `None` for an object.
#[must_use]
pub fn none() -> u64 {
    values::none_object()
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
    use asterion_abi::LENGTH;
    use asterion_runtime_objects::{memory, objects};

    use super::{none, object_array, some_object};
    use crate::text::base;

    // [TYP-30]
    #[test]
    fn an_option_of_an_object_is_the_object_or_zero() {
        let text = base::new("a");
        assert_eq!(some_object(text), text);
        assert_eq!(none(), 0);
        let array = object_array(&[text]);
        assert_eq!(memory::read(array, LENGTH), 1);
        objects::release(array);
    }
}
