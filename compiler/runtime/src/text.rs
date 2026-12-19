//! Text objects: their count, shape, length in bytes, and then the bytes in UTF-8.

use asterion_abi::{COUNT, FIELDS, Kind, LENGTH, SHAPE, Shape};

use crate::memory;
use crate::objects;

/// New text with these bytes.
pub(crate) fn new(text: &str) -> u64 {
    from_bytes(text.as_bytes())
}

/// New text with these bytes, which are UTF-8.
pub(crate) fn from_bytes(bytes: &[u8]) -> u64 {
    let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let object = objects::allocate(length.saturating_add(24));
    let shape = Shape {
        kind: Kind::Text,
        tag: 0,
        fields: 0,
    };
    memory::write(object, COUNT, 1);
    memory::write(object, SHAPE, shape.word());
    memory::write(object, LENGTH, length);
    memory::copy(object, FIELDS, bytes);
    object
}

/// The bytes of text, which the caller borrows.
pub(crate) fn bytes<'text>(text: u64) -> &'text [u8] {
    let length = usize::try_from(memory::read(text, LENGTH)).unwrap_or(0);
    memory::bytes(text, FIELDS, length)
}

/// The text as a Rust string.
pub(crate) fn string(text: u64) -> String {
    String::from_utf8_lossy(bytes(text)).into_owned()
}

/// Two texts after each other.
pub(crate) fn join(left: u64, right: u64) -> u64 {
    let mut joined = bytes(left).to_vec();
    joined.extend_from_slice(bytes(right));
    from_bytes(&joined)
}
