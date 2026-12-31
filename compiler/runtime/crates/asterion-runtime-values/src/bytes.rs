//! Arrays of `u8` and the bytes in them.

use asterion_runtime_objects::objects;

use crate::arrays;

/// A new array of `u8` with these bytes.
#[must_use]
pub fn array(bytes: &[u8]) -> u64 {
    arrays::of_numbers(bytes.iter().map(|byte| u64::from(*byte)))
}

/// The same with the bytes of several parts, one after the other.
#[must_use]
pub fn joined<Part: AsRef<[u8]>>(parts: &[Part]) -> u64 {
    let left = parts.iter().map(|part| part.as_ref().len()).sum();
    let bytes = parts.iter().flat_map(Part::as_ref);
    arrays::of_numbers(Counted { bytes, left }.map(|byte| u64::from(*byte)))
}

/// An iterator whose length was counted before.
struct Counted<Bytes> {
    bytes: Bytes,
    left: usize,
}

impl<Bytes: Iterator> Iterator for Counted<Bytes> {
    type Item = Bytes::Item;

    fn next(&mut self) -> Option<Bytes::Item> {
        let next = self.bytes.next()?;
        self.left = self.left.saturating_sub(1);
        Some(next)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left, Some(self.left))
    }
}

impl<Bytes: Iterator> ExactSizeIterator for Counted<Bytes> {}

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
