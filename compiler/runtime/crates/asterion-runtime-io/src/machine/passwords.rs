//! The keys of passwords (PRG-30).

use std::num::NonZeroU32;

use asterion_runtime_panics::failure;
use asterion_runtime_values::{bytes, text};
use ring::hmac;
use ring::pbkdf2;

/// How many rounds make a key, so that trying many passwords is slow.
const ROUNDS: u32 = 210_000;

/// How many bytes a key has.
const LENGTH: usize = 64;

/// The key that PBKDF2 makes of the text `password` and the bytes `salt`, as a new array.
#[must_use]
pub fn key(password: u64, salt: u64) -> u64 {
    let key = derive(text::bytes(password), &bytes::to_vec(salt));
    bytes::array(&key)
}

/// The key that PBKDF2 makes of `password` and `salt`.
#[must_use]
pub fn derive(password: &[u8], salt: &[u8]) -> [u8; LENGTH] {
    let Some(rounds) = NonZeroU32::new(ROUNDS) else {
        failure::panic("the key of a password needs rounds");
    };
    let mut key = [0_u8; LENGTH];
    pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA512, rounds, salt, password, &mut key);
    key
}

/// Whether the two keys are the same, compared in constant time.
#[must_use]
pub fn same(made: u64, key: u64) -> bool {
    let made = bytes::to_vec(made);
    let key = bytes::to_vec(key);
    if made.len() != key.len() {
        return false;
    }
    let secret = hmac::Key::new(hmac::HMAC_SHA256, &made);
    let tag = hmac::sign(&secret, &made);
    hmac::verify(&secret, &key, tag.as_ref()).is_ok()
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
