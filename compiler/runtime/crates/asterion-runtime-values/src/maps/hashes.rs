//! The hashes by which a map finds its keys (TYP-91, decision 0115).
//!
//! They are the same in each run and on each machine. Somebody who knows that can make keys with the same
//! hash, and those are kept in their order beside the others (`hashed.rs`), so nothing gets slow by it.
//!
//! A hash of 0 says that there is none, because a part of the key is compared by code that a program wrote.
//! Then the key as a whole has none either.

/// Words without a pattern, from the digits of pi.
const FIRST: u64 = 0x243f_6a88_85a3_08d3;
const SECOND: u64 = 0x1319_8a2e_0370_7345;
const THIRD: u64 = 0xa409_3822_299f_31d1;

/// The hash of a number, a character, or a `Bool`, whose word says what it is.
#[must_use]
pub fn word(word: u64) -> u64 {
    marked(folded(word ^ FIRST, SECOND))
}

/// The hash of an `f64`, which is the same for values that are equal (TYP-47): both zeros, and all `NaN`.
#[must_use]
pub fn double(bits: u64) -> u64 {
    let number = f64::from_bits(bits);
    if number.is_nan() {
        return word(f64::NAN.to_bits());
    }
    word(if number == 0.0 { 0 } else { bits })
}

/// The hash of a text.
#[must_use]
pub fn text(bytes: &[u8]) -> u64 {
    let length = u64::try_from(bytes.len()).unwrap_or(0);
    // Spread over the word, so that no byte of the text can take it back.
    let mut before = FIRST ^ length.wrapping_mul(THIRD);
    let (first, last) = if let (Some(first), Some(last)) = (bytes.first_chunk(), bytes.last_chunk())
    {
        let mut left = bytes;
        while let Some((block, rest)) = left.split_first_chunk::<16>() {
            if rest.is_empty() {
                break;
            }
            let (one, two) = halves(*block);
            before = folded(one ^ SECOND, two ^ before);
            left = rest;
        }
        let end = bytes.last_chunk::<16>().map(|block| halves(*block));
        end.unwrap_or((u64::from_le_bytes(*first), u64::from_le_bytes(*last)))
    } else {
        short(bytes)
    };
    marked(folded(folded(first ^ before, last ^ SECOND), THIRD))
}

/// The two words of a block.
fn halves(block: [u8; 16]) -> (u64, u64) {
    let both = u128::from_le_bytes(block);
    let low = u64::try_from(both & u128::from(u64::MAX)).unwrap_or(0);
    (low, u64::try_from(both >> 64).unwrap_or(0))
}

/// Two words with all bytes of a text of at most seven.
fn short(bytes: &[u8]) -> (u64, u64) {
    if let (Some(first), Some(last)) = (bytes.first_chunk(), bytes.last_chunk()) {
        let word = |bytes: [u8; 4]| u64::from(u32::from_le_bytes(bytes));
        return (word(*first), word(*last));
    }
    let word = bytes
        .iter()
        .fold(0, |word, byte| word << 8 | u64::from(*byte));
    (word, 0)
}

/// The hash of something with two parts, in this order. More parts are hashed two by two.
#[must_use]
pub fn both(first: u64, second: u64) -> u64 {
    if first == 0 || second == 0 {
        return 0;
    }
    marked(folded(first ^ SECOND, second ^ THIRD))
}

/// The two halves of the product together, so that each bit of both sides changes each of the result.
#[inline]
fn folded(left: u64, right: u64) -> u64 {
    let product = u128::from(left) * u128::from(right);
    let bytes = halves(product.to_le_bytes());
    bytes.0 ^ bytes.1
}

/// The hash, which is not 0.
#[inline]
fn marked(hash: u64) -> u64 {
    hash | u64::from(hash == 0)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{both, double, text, word};

    // [TYP-47]
    #[test]
    fn floats_that_are_equal_have_one_hash() {
        assert_eq!(double(0.0_f64.to_bits()), double((-0.0_f64).to_bits()));
        assert_eq!(double(f64::NAN.to_bits()), double((-f64::NAN).to_bits()));
        assert_ne!(double(1.0_f64.to_bits()), double(2.0_f64.to_bits()));
    }

    // [TYP-91]
    #[test]
    fn texts_of_every_length_differ_in_each_byte() {
        let mut seen = BTreeSet::new();
        let mut count = 0;
        for length in 0..70 {
            let mut bytes = vec![b'a'; length];
            assert!(seen.insert(text(&bytes)), "{length}");
            count += 1;
            for at in 0..length {
                bytes[at] = b'b';
                assert!(seen.insert(text(&bytes)), "{length}, {at}");
                bytes[at] = b'a';
                count += 1;
            }
        }
        assert_eq!(seen.len(), count);
    }

    // [TYP-91]
    #[test]
    fn parts_have_their_place_and_pass_on_that_there_is_no_hash() {
        let (one, two) = (word(1), word(2));
        assert_ne!(both(one, two), both(two, one));
        assert_ne!(both(text(b"ab"), text(b"c")), both(text(b"a"), text(b"bc")));
        assert_eq!((both(0, one), both(one, 0)), (0, 0));
    }
}
