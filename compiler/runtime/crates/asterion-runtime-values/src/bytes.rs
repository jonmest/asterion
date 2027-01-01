//! Arrays of `u8` and the bytes in them.

use std::io;
use std::mem::MaybeUninit;
use std::ptr;

use asterion_abi::Kind;
use asterion_runtime_objects::memory;
use asterion_runtime_objects::objects::{self, Own};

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

/// The number of bytes in an array of `u8`.
#[must_use]
#[inline]
pub fn len(array: u64) -> usize {
    usize::try_from(arrays::length(array)).unwrap_or(usize::MAX)
}

/// Appends the bytes of an array of `u8` to `out`.
pub fn append_to_vec(array: u64, out: &mut Vec<u8>) {
    out.extend(arrays::words(array).iter().map(low_byte));
}

fn low_byte(word: &u64) -> u8 {
    let [low, ..] = word.to_le_bytes();
    low
}

/// A new array of `u8` with the bytes that `fill` writes into uninitialized room of at most `room`
/// bytes. `fill` gives how many bytes it wrote, from the start, and `None` if it wrote none.
///
/// # Errors
/// That of `fill`.
pub fn read_with(
    room: usize,
    fill: impl FnOnce(&mut [MaybeUninit<u8>]) -> io::Result<usize>,
) -> io::Result<Option<u64>> {
    let mut array = Own::new(u64::try_from(room).unwrap_or(u64::MAX), Kind::Numbers);
    let address = objects::elements(array.array());
    let place = memory::pointer::<MaybeUninit<u8>>(address);
    // SAFETY: the new array has room for `room` words, so its memory has `8 * room` bytes, and
    // nothing else refers to it. `fill` only writes into the first `room` bytes.
    let place = unsafe { std::slice::from_raw_parts_mut(place, room) };
    let filled = match fill(place) {
        Ok(filled) => filled.min(room),
        Err(error) => {
            objects::release(array.array());
            return Err(error);
        }
    };
    if filled == 0 {
        objects::release(array.array());
        return Ok(None);
    }
    widen(&mut array, address, filled);
    Ok(Some(array.done()))
}

/// Widens the first `filled` bytes at `address` into the words of `array`, from the end backwards so
/// that a word never overwrites a byte that is not read yet.
fn widen(array: &mut Own, address: u64, filled: usize) {
    let source = memory::pointer::<u8>(address);
    for index in (0..filled).rev() {
        // SAFETY: `fill` wrote the bytes from `address` up to `filled`, and writing the word at
        // `index * 8` touches bytes after `index` for every index below `filled`.
        let byte = unsafe { ptr::read(source.add(index)) };
        array.set(u64::try_from(index).unwrap_or(0), u64::from(byte));
    }
    array.set_length(u64::try_from(filled).unwrap_or(0));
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
    use std::io;

    use asterion_runtime_objects::objects;

    use super::{
        append_to_vec, array, chunks, joined, len, read_with, to_vec, to_vec_prefixed, write_into,
    };

    #[test]
    fn bytes_go_into_an_array_and_come_back() {
        let made = array(&[0, 7, 255]);
        assert_eq!(to_vec(made), vec![0, 7, 255]);
        let mut appended = vec![9];
        append_to_vec(made, &mut appended);
        assert_eq!(appended, vec![9, 0, 7, 255]);
        let mut written = vec![9; 10];
        write_into(made, &mut written);
        assert_eq!(written, vec![0, 7, 255]);
        let mut seen = Vec::new();
        chunks(made, |part| seen.extend_from_slice(part));
        assert_eq!(seen, vec![0, 7, 255]);
        objects::release(made);
        let made = joined(&[&[1, 2][..], &[], &[3]]);
        assert_eq!(to_vec(made), vec![1, 2, 3]);
        assert_eq!(to_vec_prefixed(made, &[9, 8]), vec![9, 8, 1, 2, 3]);
        objects::release(made);
    }

    // [PRG-13]
    #[test]
    fn bytes_read_into_an_array_keep_their_places() {
        let made = read_with(10, |room| {
            for (place, byte) in room.iter_mut().zip(b"\0\x07\xff") {
                place.write(*byte);
            }
            Ok::<usize, io::Error>(3)
        })
        .unwrap()
        .unwrap();
        assert_eq!(len(made), 3);
        assert_eq!(to_vec(made), vec![0, 7, 255]);
        objects::release(made);
        let empty = read_with(10, |_| Ok(0)).unwrap();
        assert!(empty.is_none());
        let failed = read_with(10, |_| Err(io::Error::other("no")));
        assert!(failed.is_err());
    }
}
