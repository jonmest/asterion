//! Arrays of `u8` and the bytes in them.

use asterion_runtime_objects::objects;

use crate::arrays;

/// A new array of `u8` with these bytes.
#[must_use]
#[inline]
pub fn array(bytes: &[u8]) -> u64 {
    arrays::of_numbers(bytes.iter().map(|byte| u64::from(*byte)))
}

/// The same with the bytes of several parts, one after the other.
#[must_use]
pub fn joined<Part: AsRef<[u8]>>(parts: &[Part]) -> u64 {
    arrays::of_bytes(parts)
}

/// A new array of `u8` with these bytes, which are a secret: its memory is overwritten when it is
/// freed.
#[must_use]
pub fn secret(bytes: &[u8]) -> u64 {
    let made = array(bytes);
    let secret = objects::hidden(made);
    objects::drop_reference(made);
    secret
}

/// The bytes of an array of `u8`.
#[must_use]
pub fn to_vec(array: u64) -> Vec<u8> {
    to_vec_prefixed(array, &[])
}

/// The bytes of an array of `u8`, with `prefix` before them, in one new buffer.
#[must_use]
pub fn to_vec_prefixed(array: u64, prefix: &[u8]) -> Vec<u8> {
    let words = arrays::words(array);
    let mut bytes = Vec::with_capacity(prefix.len().saturating_add(words.len()));
    bytes.extend_from_slice(prefix);
    for word in words {
        let [low, ..] = word.to_le_bytes();
        bytes.push(low);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{array, joined, to_vec, to_vec_prefixed};

    #[test]
    fn bytes_go_into_an_array_and_come_back() {
        let made = array(&[0, 7, 255]);
        assert_eq!(to_vec(made), vec![0, 7, 255]);
        objects::release(made);
        let made = joined(&[&[1, 2][..], &[], &[3]]);
        assert_eq!(to_vec(made), vec![1, 2, 3]);
        assert_eq!(to_vec_prefixed(made, &[9, 8]), vec![9, 8, 1, 2, 3]);
        objects::release(made);
    }
}
