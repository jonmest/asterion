//! Digests of bytes, and signatures of bytes with a secret (PRG-32).

use asterion_runtime_values::bytes;
use ring::{digest, hmac};

/// The 32 bytes that SHA-256 makes of the bytes `of`, as a new array.
#[must_use]
pub fn sha256(of: u64) -> u64 {
    bytes::array(digest::digest(&digest::SHA256, &bytes::to_vec(of)).as_ref())
}

/// The 32 bytes that HMAC-SHA-256 makes of the bytes `of` with the bytes `key`, as a new array.
#[must_use]
pub fn hmac_sha256(key: u64, of: u64) -> u64 {
    let key = hmac::Key::new(hmac::HMAC_SHA256, &bytes::to_vec(key));
    bytes::array(hmac::sign(&key, &bytes::to_vec(of)).as_ref())
}
