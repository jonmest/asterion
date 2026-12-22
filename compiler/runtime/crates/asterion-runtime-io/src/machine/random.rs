//! Secure random bytes (PRG-15).

use std::io::{self, ErrorKind};

use asterion_abi::Kind;
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_panics::failure;

/// The size of the part that is made and put into the array at a time.
const PART: u64 = 4096;

/// A new array of `count` bytes from the secure source of the system.
#[must_use]
pub fn bytes(count: u64) -> u64 {
    if u32::try_from(count).is_err() {
        failure::panic("the array is too large");
    }
    let array = objects::new_array(count, Kind::Numbers);
    let mut buffer = [0u8; 4096];
    let mut done = 0u64;
    while done < count {
        let remaining = count - done;
        let wanted = usize::try_from(remaining.min(PART)).unwrap_or(0);
        let Some(part) = buffer.get_mut(..wanted) else {
            failure::panic("cannot fill a part of the random array");
        };
        fill(part);
        for (offset, byte) in part.iter().enumerate() {
            let position = done.saturating_add(u64::try_from(offset).unwrap_or(0));
            if let Ok(position) = u32::try_from(position) {
                memory::write(array, objects::field_offset(position), u64::from(*byte));
            }
        }
        done = done.saturating_add(u64::try_from(wanted).unwrap_or(0));
    }
    array
}

/// Fills `bytes` from the secure source of the system.
pub(crate) fn fill(bytes: &mut [u8]) {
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
mod tests {
    use asterion_runtime_objects::objects;

    use super::bytes;

    #[test]
    fn random_bytes_have_the_length_that_was_asked_for() {
        let empty = bytes(0);
        assert_eq!(objects::field_count(empty), 0);
        objects::release(empty);
        let some = bytes(300);
        assert_eq!(objects::field_count(some), 300);
        let mut positions = 0..300u32;
        let all_are_bytes = positions.all(|position| objects::field(some, position) <= 255);
        assert!(all_are_bytes);
        objects::release(some);
    }
}
