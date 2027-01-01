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
    let bytes = arrays::words(array).iter().map(|word| {
        let [low, ..] = word.to_le_bytes();
        low
    });
    bytes.collect()
}

/// The same as `to_vec`, into a buffer that may already have room.
pub fn write_into(array: u64, out: &mut Vec<u8>) {
    let words = arrays::words(array);
    out.clear();
    out.reserve(words.len());
    for word in words {
        let [low, ..] = word.to_le_bytes();
        out.push(low);
    }
}

/// Visits the bytes of an array of `u8` in pieces, without making a copy of all of them.
pub fn chunks(array: u64, mut visit: impl FnMut(&[u8])) {
    /// The largest piece that is put together before it is given.
    const PIECE: usize = 4096;
    let mut buffer = [0_u8; PIECE];
    for words in arrays::words(array).chunks(PIECE) {
        let mut count = 0;
        for (place, word) in buffer.iter_mut().zip(words) {
            let [low, ..] = word.to_le_bytes();
            *place = low;
            count += 1;
        }
        visit(buffer.get(..count).unwrap_or_default());
    }
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{array, chunks, joined, to_vec, write_into};

    #[test]
    fn bytes_go_into_an_array_and_come_back() {
        let made = array(&[0, 7, 255]);
        assert_eq!(to_vec(made), vec![0, 7, 255]);
        let mut written = vec![9; 10];
        write_into(made, &mut written);
        assert_eq!(written, vec![0, 7, 255]);
        let mut seen = Vec::new();
        chunks(made, |part| seen.extend_from_slice(part));
        assert_eq!(seen, vec![0, 7, 255]);
        objects::release(made);
        let made = joined(&[&[1, 2][..], &[], &[3]]);
        assert_eq!(to_vec(made), vec![1, 2, 3]);
        objects::release(made);
    }
}
