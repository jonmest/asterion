//! The keys of passwords (PRG-30).

use std::num::NonZeroU32;

use asterion_runtime_panics::failure;
use asterion_runtime_values::{bytes, text};
use ring::constant_time;
use ring::pbkdf2;

/// How many rounds make a key, so that trying many passwords is slow.
const ROUNDS: u32 = 210_000;

/// How many bytes a key has.
const LENGTH: usize = 64;

/// The key that PBKDF2 makes of the text `password` and the bytes `salt`, as a new array.
#[must_use]
pub fn key(password: u64, salt: u64) -> u64 {
    let Some(rounds) = NonZeroU32::new(ROUNDS) else {
        failure::panic("the key of a password needs rounds");
    };
    let mut key = [0_u8; LENGTH];
    let salt = bytes::to_vec(salt);
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA512,
        rounds,
        &salt,
        text::bytes(password),
        &mut key,
    );
    bytes::array(&key)
}

/// Whether the two keys are the same, compared in constant time.
#[must_use]
pub fn same(made: u64, key: u64) -> bool {
    let made = bytes::to_vec(made);
    let key = bytes::to_vec(key);
    constant_time::verify_slices_are_equal(&made, &key).is_ok()
}

#[cfg(test)]
mod tests {
    use asterion_runtime_values::bytes;

    use super::same;

    // [PRG-30]
    #[test]
    fn keys_are_the_same_only_when_all_their_bytes_are() {
        let left = bytes::array(&[1, 2, 3, 4]);
        let right = bytes::array(&[1, 2, 3, 4]);
        let other = bytes::array(&[1, 2, 3, 5]);
        let shorter = bytes::array(&[1, 2, 3]);
        assert!(same(left, right));
        assert!(!same(left, other));
        assert!(!same(left, shorter));
    }
}
