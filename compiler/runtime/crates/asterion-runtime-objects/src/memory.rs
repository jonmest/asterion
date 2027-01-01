//! Reading and writing the words of objects. Compiled code hands the runtime library addresses as
//! words; this is the only place that turns them back into pointers.

use asterion_abi::HEADER;
use std::ptr;
use std::slice;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The pointer for an address that compiled code or this library made.
#[must_use]
pub fn pointer<T>(address: u64) -> *mut T {
    let address = usize::try_from(address).unwrap_or_default();
    ptr::with_exposed_provenance_mut::<T>(address)
}

/// The address of a pointer, as compiled code sees it.
pub fn address<T>(pointer: *mut T) -> u64 {
    u64::try_from(pointer.expose_provenance()).unwrap_or_default()
}

/// The word at `offset` bytes after `object`.
#[must_use]
pub fn read(object: u64, offset: i32) -> u64 {
    let place = pointer::<u64>(shifted(object, offset));
    // SAFETY: `object` is the address of a live object, which compiled code or this library made,
    // and `offset` is the place of one of its words, which are aligned to 8 bytes.
    unsafe { place.read() }
}

/// Writes the word at `offset` bytes after `object`.
pub fn write(object: u64, offset: i32, word: u64) {
    let place = pointer::<u64>(shifted(object, offset));
    // SAFETY: as in `read`; the object is not shared with another task while this changes it.
    unsafe { place.write(word) }
}

/// The word at `offset` bytes after `object`, read as an atomic number. A word that tasks change
/// at the same time is read this way even when the reader expects only to look at it.
#[must_use]
#[inline]
pub fn read_atomic(object: u64, offset: i32) -> u64 {
    atomic_word(object, offset).load(Ordering::Relaxed)
}

/// The header word of `object`, read as an atomic number. Shared objects change it with atomic
/// operations, so readers use the same kind of access.
#[must_use]
#[inline]
pub fn read_header(object: u64) -> u64 {
    read_atomic(object, HEADER)
}

/// The header word of `object`, with its count and the low word of its shape, as an atomic
/// number.
#[must_use]
pub fn atomic_header<'object>(object: u64) -> &'object AtomicU64 {
    let place = pointer::<u64>(object);
    // SAFETY: the header is the first word of a live object, aligned to 8 bytes, and while the
    // object is shared, every task changes it only with atomic operations.
    unsafe { AtomicU64::from_ptr(place) }
}

/// The reference count of `object`.
#[must_use]
pub fn read_count(object: u64) -> i64 {
    asterion_abi::header_count(atomic_header(object).load(Ordering::Relaxed))
}

/// Writes the reference count of `object`, while only one task can reach it.
pub fn write_count(object: u64, count: i64) {
    let word = atomic_header(object).load(Ordering::Relaxed);
    write(object, HEADER, asterion_abi::with_count(word, count));
}

/// The word at `offset` in `object`, as an atomic number, for a word that tasks change at the
/// same time.
#[must_use]
pub fn atomic_word<'object>(object: u64, offset: i32) -> &'object AtomicU64 {
    let place = pointer::<u64>(shifted(object, offset));
    // SAFETY: the word is in a live object, aligned to 8 bytes, and every task changes it only
    // with atomic operations.
    unsafe { AtomicU64::from_ptr(place) }
}

/// The bytes from `offset` after `object`, `length` of them.
#[must_use]
pub fn bytes<'object>(object: u64, offset: i32, length: usize) -> &'object [u8] {
    let start = pointer::<u8>(shifted(object, offset));
    // SAFETY: `object` is a live text object, whose `length` bytes start at `offset`; nothing
    // changes them while the caller borrows the text.
    unsafe { slice::from_raw_parts(start, length) }
}

/// The bytes from `offset` after `object`, `length` of them, which the caller may change.
#[must_use]
pub fn bytes_mut<'object>(object: u64, offset: i32, length: usize) -> &'object mut [u8] {
    let start = pointer::<u8>(shifted(object, offset));
    // SAFETY: `object` is a new text that nothing else reaches, and the caller fills these bytes once.
    unsafe { slice::from_raw_parts_mut(start, length) }
}

/// `length` words from an address in an object, which the caller only reads.
#[must_use]
pub fn words<'object>(address: u64, length: usize) -> &'object [u64] {
    // SAFETY: the words are elements or fields of a live object, which start at an 8-byte boundary,
    // and the caller borrows them while nothing changes them.
    unsafe { slice::from_raw_parts(pointer(address), length) }
}

/// `length` words from an address in an object, which are changed through this borrow alone.
#[must_use]
pub fn words_mut<'object>(address: u64, length: usize) -> &'object mut [u64] {
    // SAFETY: the words are elements or fields of a live object, which start at an 8-byte boundary,
    // and the caller changes them while nothing else reaches the object.
    unsafe { slice::from_raw_parts_mut(pointer(address), length) }
}

/// Copies `bytes` to `offset` bytes after `object`.
pub fn copy(object: u64, offset: i32, bytes: &[u8]) {
    let start = pointer::<u8>(shifted(object, offset));
    // SAFETY: the caller reserved room for `bytes` at that place of a new object, which nothing
    // else refers to yet.
    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len()) }
}

/// Copies `bytes` to `at` bytes after `object`.
pub fn copy_at(object: u64, at: usize, bytes: &[u8]) {
    let offset = u64::try_from(at).unwrap_or(u64::MAX);
    let start = pointer::<u8>(object.wrapping_add(offset));
    // SAFETY: the caller reserved room for `bytes` at that place of a new object, which nothing
    // else refers to yet.
    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len()) }
}

/// What is moved at once inside of an object.
type Block = [u8; 64];

/// Copies `length` bytes inside `object` from `from` to `to`, which may overlap.
pub fn copy_within(object: u64, from: usize, to: usize, length: usize) {
    let from = u64::try_from(from).unwrap_or(u64::MAX);
    let to = u64::try_from(to).unwrap_or(u64::MAX);
    let source = pointer::<u8>(object.wrapping_add(from));
    let target = pointer::<u8>(object.wrapping_add(to));
    let mut left = length;
    if from < to && to - from < u64::try_from(length).unwrap_or(u64::MAX) {
        // The `memmove` of musl goes backwards one word at a time, which takes ten times as long.
        while let Some(before) = left.checked_sub(size_of::<Block>()) {
            left = before;
            let start = source.wrapping_add(left).cast::<Block>();
            // SAFETY: the block lies within the object the caller owns, and nothing written so far is in it.
            let block = unsafe { start.read_unaligned() };
            let place = target.wrapping_add(left).cast::<Block>();
            // SAFETY: the same for the target. What this covers of the source was read already.
            unsafe { place.write_unaligned(block) }
        }
    }
    // SAFETY: both ranges lie within the object the caller owns, and `copy` handles overlap.
    unsafe { ptr::copy(source, target, left) }
}

/// Overwrites the `length` bytes from `object` with `byte`.
pub fn fill(object: u64, length: usize, byte: u8) {
    let start = pointer::<u8>(object);
    // SAFETY: the caller owns the `length` bytes of a freed object, which nothing else uses.
    unsafe { ptr::write_bytes(start, byte, length) }
}

/// Overwrites `words` words from `offset` after `object` with zeros, also when nobody reads them
/// again.
pub fn wipe(object: u64, offset: i32, words: u64) {
    let start = pointer::<u64>(shifted(object, offset));
    let mut left = usize::try_from(words).unwrap_or(0);
    let mut at = start;
    while left >= 4 {
        for step in 0..4 {
            let place = at.wrapping_add(step);
            // SAFETY: the caller owns the object, whose `words` words start at `offset`, and
            // nothing else uses it.
            unsafe { place.write_volatile(0) };
        }
        at = at.wrapping_add(4);
        left -= 4;
    }
    while left != 0 {
        // SAFETY: the caller owns the object, whose `words` words start at `offset`, and nothing
        // else uses it.
        unsafe { at.write_volatile(0) };
        at = at.wrapping_add(1);
        left -= 1;
    }
}

/// The word that an object holds for a value that `Arc` keeps: its address, which keeps one
/// reference to the value until `arc_take` takes it back.
pub fn arc_word<T>(value: Arc<T>) -> u64 {
    address(Arc::into_raw(value).cast_mut())
}

/// A new reference to the value of a word from `arc_word`, which the word keeps as well.
#[must_use]
pub fn arc_clone<T>(word: u64) -> Arc<T> {
    let pointer = pointer::<T>(word).cast_const();
    // SAFETY: the word came from `arc_word` for a value of the type `T`, and the object that holds
    // it is alive, so the word still keeps its reference.
    unsafe { Arc::increment_strong_count(pointer) };
    // SAFETY: as above; the count was just raised for this reference.
    unsafe { Arc::from_raw(pointer) }
}

/// The value of a word from `arc_word`, without a reference of its own: only for as long as the caller has the object
/// that holds the word.
#[must_use]
pub fn arc_value<'object, T>(word: u64) -> &'object T {
    let pointer = pointer::<T>(word).cast_const();
    // SAFETY: the word came from `arc_word` for a value of the type `T`, and the object that holds it keeps its
    // reference. Compiled code has every argument that it passes until the call comes back.
    unsafe { &*pointer }
}

/// Takes back the reference that a word from `arc_word` keeps, when the object that holds it is
/// freed.
#[must_use]
pub fn arc_take<T>(word: u64) -> Arc<T> {
    let pointer = pointer::<T>(word).cast_const();
    // SAFETY: the word came from `arc_word` for a value of the type `T`, and kept its reference
    // until now; the object that held it is freed, so nothing takes it back again.
    unsafe { Arc::from_raw(pointer) }
}

fn shifted(object: u64, offset: i32) -> u64 {
    object.wrapping_add_signed(i64::from(offset))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;

    use super::{address, arc_clone, arc_take, arc_value, arc_word, wipe};

    // [ARC-11]
    #[test]
    fn a_value_is_looked_at_through_its_word_until_the_last_object_lets_go_of_it() {
        let value = Arc::new(AtomicU64::new(0));
        let words: Vec<u64> = (0..3).map(|_| arc_word(Arc::clone(&value))).collect();
        let threads: Vec<_> = words
            .into_iter()
            .map(|word| {
                thread::spawn(move || {
                    arc_value::<AtomicU64>(word).fetch_add(1, Ordering::Relaxed);
                    let own = arc_clone::<AtomicU64>(word);
                    drop(arc_take::<AtomicU64>(word));
                    own.fetch_add(1, Ordering::Relaxed);
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(value.load(Ordering::Relaxed), 6);
        assert_eq!(Arc::strong_count(&value), 1);
    }

    // [PRG-36]
    #[test]
    fn writing_zeros_in_batches_clears_every_word() {
        for count in 0..12 {
            let mut words = vec![u64::MAX; count];
            wipe(
                address(words.as_mut_ptr()),
                0,
                u64::try_from(count).unwrap(),
            );
            assert!(words.iter().all(|word| *word == 0), "{count}");
        }
    }
}
