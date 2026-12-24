//! Arrays of `u8` and the bytes in them.

use asterion_abi::Kind;
use asterion_runtime_objects::objects;

use crate::{arrays, values};

/// A new array of `u8` with these bytes.
#[must_use]
pub fn array(bytes: &[u8]) -> u64 {
    let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let array = objects::new_array(length, Kind::Numbers);
    let words = values::field_words_mut(array, bytes.len());
    for (word, byte) in words.iter_mut().zip(bytes) {
        *word = u64::from(*byte);
    }
    array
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
    let length = usize::try_from(arrays::length(array)).unwrap_or(0);
    let words = values::field_words(array, length).iter();
    let bytes = words.map(|word| {
        let [low, ..] = word.to_le_bytes();
        low
    });
    bytes.collect()
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{array, to_vec};

    #[test]
    fn bytes_go_into_an_array_and_come_back() {
        let made = array(&[0, 7, 255]);
        assert_eq!(to_vec(made), vec![0, 7, 255]);
        objects::release(made);
    }
}
