//! Hiding bytes and protecting them from changes (PRG-38).

use asterion_runtime_values::{bytes, text};
use ring::aead::{self, Aad, LessSafeKey, Nonce, UnboundKey};

use super::secrets::{option, secret, secret_option};

/// The key of the algorithm with this name, if it has the right length.
fn key(algorithm: u64, key: u64) -> Option<LessSafeKey> {
    let algorithm = match text::bytes(algorithm) {
        b"aes-128-gcm" => &aead::AES_128_GCM,
        b"aes-256-gcm" => &aead::AES_256_GCM,
        b"chacha20-poly1305" => &aead::CHACHA20_POLY1305,
        _ => return None,
    };
    let key = UnboundKey::new(algorithm, &secret(key)).ok()?;
    Some(LessSafeKey::new(key))
}

/// The bytes `clear` hidden, with the 16 bytes that protect them at the end, or `None` if the key
/// or the nonce has the wrong length.
#[must_use]
pub fn seal(algorithm: u64, with: u64, nonce: u64, bound: u64, clear: u64) -> u64 {
    let sealed = || {
        let key = key(algorithm, with)?;
        let nonce = Nonce::try_assume_unique_for_key(&bytes::to_vec(nonce)).ok()?;
        let bound = Aad::from(bytes::to_vec(bound));
        // The bytes are hidden in place, so no copy of them stays.
        let mut work = bytes::to_vec(clear);
        let tag = key
            .seal_in_place_separate_tag(nonce, bound, &mut work)
            .ok()?;
        work.extend_from_slice(tag.as_ref());
        Some(work)
    };
    option(sealed().as_deref())
}

/// The bytes that `seal` hid in `sealed`, or `None` if anything is different.
#[must_use]
pub fn open(algorithm: u64, with: u64, nonce: u64, bound: u64, sealed: u64) -> u64 {
    let opened = || {
        let key = key(algorithm, with)?;
        let nonce = Nonce::try_assume_unique_for_key(&bytes::to_vec(nonce)).ok()?;
        let bound = Aad::from(bytes::to_vec(bound));
        let mut work = secret(sealed);
        let length = key.open_in_place(nonce, bound, &mut work).ok()?.len();
        work.truncate(length);
        Some(work)
    };
    let opened = opened();
    secret_option(opened.as_ref().map(|opened| opened.as_slice()))
}
