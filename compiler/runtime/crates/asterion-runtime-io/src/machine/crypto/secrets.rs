//! Arrays of bytes that are secrets, and what the functions of this folder give back.

use asterion_runtime_objects::objects;
use asterion_runtime_values::{bytes, text};
use ring::hmac;
use zeroize::Zeroizing;

/// The bytes of an array that may be a secret, which are overwritten when they are let go of.
pub(super) fn secret(array: u64) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(bytes::to_vec(array))
}

/// `Some` with an array of these bytes, or `None`.
pub(super) fn option(made: Option<&[u8]>) -> u64 {
    made.map_or_else(text::none, |made| text::some_object(bytes::array(made)))
}

/// The same for bytes that are a secret.
#[must_use]
pub fn secret_option(made: Option<&[u8]>) -> u64 {
    made.map_or_else(text::none, |made| text::some_object(bytes::secret(made)))
}

/// The same bytes, whose memory is overwritten when it is freed.
#[must_use]
pub fn hide(array: u64) -> u64 {
    objects::hidden(array)
}

/// Whether the two arrays have the same bytes, compared in constant time.
#[must_use]
pub fn same(made: u64, others: u64) -> bool {
    let made = secret(made);
    let others = secret(others);
    if made.len() != others.len() {
        return false;
    }
    let key = hmac::Key::new(hmac::HMAC_SHA256, &made);
    let tag = hmac::sign(&key, &made);
    hmac::verify(&key, &others, tag.as_ref()).is_ok()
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
