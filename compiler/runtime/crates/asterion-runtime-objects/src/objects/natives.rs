//! Objects that only the runtime library knows from inside, such as an open file.

use asterion_abi::{COUNT, FIELDS, Kind, MASK, Native, SHAPE, Shape};

use crate::{memory, objects};

/// A new object of the kind `Native` with these words after the one that says what it is. This is the only place that
/// makes one, so that each is in the list of `asterion-abi`, by which a test asks the compiler what it knows of it.
#[must_use]
pub fn native(what: Native, words: &[u64]) -> u64 {
    let fields = u32::try_from(words.len()).unwrap_or(0).saturating_add(1);
    let start = u64::from(FIELDS.unsigned_abs());
    let object = objects::allocate(start.saturating_add(u64::from(fields) * 8));
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Native,
        tag: 0,
        fields,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    memory::write(object, objects::field_offset(0), what.code());
    for (field, word) in (1..).zip(words) {
        memory::write(object, objects::field_offset(field), *word);
    }
    object
}
