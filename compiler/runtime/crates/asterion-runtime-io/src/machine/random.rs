//! Secure random bytes (PRG-15).

use std::cell::RefCell;
use std::io::{self, ErrorKind};
use std::mem;

use asterion_abi::Kind;
use asterion_runtime_objects::objects::Own;
use asterion_runtime_panics::failure;

/// The size of the part that is made and put into the array at a time.
const PART: u64 = 4096;

/// A new array of `count` bytes from the secure source of the system.
#[must_use]
pub fn bytes(count: u64) -> u64 {
    if u32::try_from(count).is_err() {
        failure::panic("the array is too large");
    }
    let mut array = Own::new(count, Kind::Numbers);
    let mut buffer = [0u8; 4096];
    let mut done = 0u64;
    while done < count {
        let remaining = count - done;
        let wanted = usize::try_from(remaining.min(PART)).unwrap_or(0);
        let Some(part) = buffer.get_mut(..wanted) else {
            failure::panic("cannot fill a part of the random array");
        };
        if part.len() <= SMALL {
            fill_small(part);
        } else {
            fill(part);
        }
        for (offset, byte) in part.iter().enumerate() {
            let position = done.saturating_add(u64::try_from(offset).unwrap_or(0));
            array.set(position, u64::from(*byte));
        }
        done = done.saturating_add(u64::try_from(wanted).unwrap_or(0));
    }
    array.done()
}

/// Up to how many bytes come from the numbers that are asked for ahead: those of a number, an ID, or
/// a key.
const SMALL: usize = 32;

/// How many numbers are asked of the system at once.
const KEPT: usize = 128;

thread_local! {
    /// Random numbers of 8 bytes that nobody got yet. Each one is forgotten when it is given out, so
    /// whoever reads the memory of the program later learns nothing about those before.
    static NUMBERS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// Fills a few bytes. The system is asked for many at once, because a call for each number would take
/// most of the time. This is for names that nobody can guess, and not for secrets that outlive the call.
pub(crate) fn fill_small(bytes: &mut [u8]) {
    for part in bytes.chunks_mut(8) {
        for (byte, new) in part.iter_mut().zip(number().to_ne_bytes()) {
            *byte = new;
        }
    }
}

/// 64 bits from the secure source of the system.
fn number() -> u64 {
    NUMBERS.with_borrow_mut(|numbers| {
        if let Some(number) = numbers.last_mut().map(mem::take) {
            numbers.pop();
            return number;
        }
        let mut bytes = [0u8; KEPT * 8];
        fill(&mut bytes);
        let (parts, _) = bytes.as_chunks::<8>();
        numbers.extend(parts.iter().map(|part| u64::from_ne_bytes(*part)));
        numbers.pop().unwrap_or_default()
    })
}

/// Fills `bytes` from the secure source of the system.
pub(crate) fn fill(bytes: &mut [u8]) {
    #[cfg(test)]
    SYSTEM_FILLS.with(|fills| fills.set(fills.get().saturating_add(1)));
    let mut filled = 0usize;
    while let Some(rest) = bytes.get_mut(filled..) {
        if rest.is_empty() {
            return;
        }
        // SAFETY: `rest` is a live mutable slice, and `getrandom` writes at most its length
        // bytes into it.
        let result = unsafe { libc::getrandom(rest.as_mut_ptr().cast(), rest.len(), 0) };
        if result > 0 {
            let taken = usize::try_from(result).unwrap_or(rest.len());
            filled = filled.saturating_add(taken);
            continue;
        }
        if result == 0 {
            failure::panic("cannot get random bytes: the system gave none");
        }
        let error = io::Error::last_os_error();
        if error.kind() == ErrorKind::Interrupted {
            continue;
        }
        failure::panic(&format!("cannot get random bytes: {error}"));
    }
}

#[cfg(test)]
thread_local! {
    static SYSTEM_FILLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{NUMBERS, SYSTEM_FILLS, bytes, fill_small};

    #[test]
    fn random_bytes_have_the_length_that_was_asked_for() {
        let empty = bytes(0);
        assert_eq!(objects::field_count(empty), 0);
        objects::release(empty);
        let some = bytes(300);
        assert_eq!(objects::field_count(some), 300);
        let mut positions = 0..300u64;
        let all_are_bytes = positions.all(|position| objects::element(some, position) <= 255);
        assert!(all_are_bytes);
        objects::release(some);
    }

    // [PRG-15]
    #[test]
    fn many_small_names_ask_the_system_at_most_once() {
        NUMBERS.with_borrow_mut(Vec::clear);
        SYSTEM_FILLS.with(|fills| fills.set(0));
        let mut name = [0u8; 8];
        for _ in 0..100 {
            fill_small(&mut name);
        }
        assert_eq!(SYSTEM_FILLS.with(std::cell::Cell::get), 1);
    }
}
