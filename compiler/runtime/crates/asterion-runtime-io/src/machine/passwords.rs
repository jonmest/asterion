//! The keys of passwords (PRG-30).

use std::num::NonZeroU32;

use asterion_runtime_panics::failure;
use asterion_runtime_values::{bytes, text};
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
