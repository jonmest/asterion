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

/// The low byte of each word of an array of `u8`.
pub(crate) fn of_words(words: &[u64]) -> impl Iterator<Item = u8> + '_ {
    words.iter().map(|word| {
        let [low, ..] = word.to_le_bytes();
        low
    })
}

/// The bytes of an array of `u8`.
#[must_use]
pub fn to_vec(array: u64) -> Vec<u8> {
    of_words(arrays::words(array)).collect()
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{array, joined, to_vec};

    #[test]
    fn bytes_go_into_an_array_and_come_back() {
        let made = array(&[0, 7, 255]);
        assert_eq!(to_vec(made), vec![0, 7, 255]);
        objects::release(made);
        let made = joined(&[&[1, 2][..], &[], &[3]]);
        assert_eq!(to_vec(made), vec![1, 2, 3]);
        objects::release(made);
    }
}
