//! Direct encoders and decoders for bytes held in arrays of `u8`, which are words in memory.

use super::{
    Alphabet, BITS, DIGITS, LETTERS, LETTERS_OF_URL, NEITHER, NO_DIGIT, SMALL, digit, letter,
    without_fill,
};

/// The byte that an array of `u8` keeps in a word.
fn low_byte(word: u64) -> u8 {
    let [low, ..] = word.to_le_bytes();
    low
}

/// Writes `bytes` at `written`, as much of them as fit, and moves `written` on.
fn write_tail(out: &mut [u8], written: &mut usize, bytes: &[u8]) {
    let room = out.len().saturating_sub(*written);
    let take = bytes.len().min(room);
    let end = (*written).saturating_add(take);
    if let (Some(place), Some(part)) = (out.get_mut(*written..end), bytes.get(..take)) {
        place.copy_from_slice(part);
        *written = end;
    }
}

/// The four letters of three bytes.
fn triple_letters(letters: &[u8; 64], first: u8, second: u8, third: u8) -> [u8; 4] {
    let bits = u32::from_be_bytes([0, first, second, third]);
    [18, 12, 6, 0].map(|shift| letter(letters, bits >> shift))
}

/// Writes the last one or two bytes of an array as base64.
fn put_tail(words: &[u64], alphabet: Alphabet, out: &mut [u8], written: &mut usize) {
    let letters = match alphabet {
        Alphabet::Usual => LETTERS,
        Alphabet::OfUrl => LETTERS_OF_URL,
    };
    match words {
        [one] => {
            let bits = u32::from(low_byte(*one)) << 4;
            let [first, second] = [letter(letters, bits >> 6), letter(letters, bits)];
            if alphabet == Alphabet::Usual {
                write_tail(out, written, &[first, second, b'=', b'=']);
            } else {
                write_tail(out, written, &[first, second]);
            }
        }
        [first, second] => {
            let bits = u32::from_be_bytes([0, 0, low_byte(*first), low_byte(*second)]) << 2;
            let [one, two, three] = [12, 6, 0].map(|shift| letter(letters, bits >> shift));
            if alphabet == Alphabet::Usual {
                write_tail(out, written, &[one, two, three, b'=']);
            } else {
                write_tail(out, written, &[one, two, three]);
            }
        }
        _ => {}
    }
}

/// Writes the base64 text of an array of bytes into `out`, which has room for it.
pub(crate) fn base64_encode_words(words: &[u64], alphabet: Alphabet, out: &mut [u8]) -> usize {
    let letters = match alphabet {
        Alphabet::Usual => LETTERS,
        Alphabet::OfUrl => LETTERS_OF_URL,
    };
    let mut written = 0usize;
    let mut triples = words.chunks_exact(3);
    let mut targets = out.chunks_exact_mut(4);
    for (triple, place) in (&mut triples).zip(&mut targets) {
        if let [first, second, third] = triple {
            let digits = triple_letters(
                letters,
                low_byte(*first),
                low_byte(*second),
                low_byte(*third),
            );
            place.copy_from_slice(&digits);
            written = written.saturating_add(4);
        }
    }
    put_tail(triples.remainder(), alphabet, out, &mut written);
    written
}

/// The three bytes of four values of six bits.
fn values_bytes(values: [u8; 4]) -> [u8; 3] {
    let bits = values
        .iter()
        .fold(0u32, |bits, value| bits << 6 | u32::from(value & 63));
    let [_, first, second, third] = bits.to_be_bytes();
    [first, second, third]
}

/// Writes one byte into the next word, if there is one.
fn put_word(target: &mut std::slice::IterMut<'_, u64>, byte: u8) {
    if let Some(place) = target.next() {
        *place = u64::from(byte);
    }
}

/// The values of four letters, and whether both alphabets still appear.
fn four_values(four: [u8; 4], seen: &mut u8) -> [u8; 4] {
    four.map(|letter| {
        let value = BITS.of(letter);
        *seen |= value;
        value & 63
    })
}

/// The last one or two letters, as bytes, if their spare bits are zero.
fn tail_bytes(rest: &[u8], seen: &mut u8) -> Option<[u8; 3]> {
    let mut values = [0u8; 4];
    for (place, letter) in values.iter_mut().zip(rest) {
        let value = BITS.of(*letter);
        *seen |= value;
        *place = value & 63;
    }
    if *seen & NEITHER == NEITHER {
        return None;
    }
    let [first, second, third] = values_bytes(values);
    let is_right = match rest.len() {
        2 => second == 0,
        3 => third == 0,
        _ => false,
    };
    is_right.then_some([first, second, third])
}

/// Writes the bytes of a base64 text into `out`, or gives false for a wrong text.
///
/// `out` has room for as many bytes as [`super::base64_decoded_length`] gives.
pub(crate) fn base64_decode_words(text: &[u8], out: &mut [u64]) -> bool {
    let Some(letters) = without_fill(text) else {
        return false;
    };
    let mut seen = 0u8;
    let mut target = out.iter_mut();
    let (fours, rest) = letters.as_chunks::<4>();
    for four in fours {
        let values = four_values(*four, &mut seen);
        if seen & NEITHER == NEITHER {
            return false;
        }
        let [first, second, third] = values_bytes(values);
        put_word(&mut target, first);
        put_word(&mut target, second);
        put_word(&mut target, third);
    }
    if rest.is_empty() {
        return seen & NEITHER != NEITHER;
    }
    if rest.len() == 1 {
        return false;
    }
    let Some([first, second, _]) = tail_bytes(rest, &mut seen) else {
        return false;
    };
    put_word(&mut target, first);
    if rest.len() == 3 {
        put_word(&mut target, second);
    }
    true
}

/// Writes the small hexadecimal text of an array of bytes into `out`.
pub(crate) fn hex_encode_words(words: &[u64], out: &mut [u8]) -> usize {
    let mut written = 0usize;
    for (word, place) in words.iter().zip(out.chunks_exact_mut(2)) {
        let byte = low_byte(*word);
        place.copy_from_slice(&[digit(SMALL, byte >> 4), digit(SMALL, byte)]);
        written = written.saturating_add(2);
    }
    if let Some(word) = words.get(written / 2) {
        let byte = low_byte(*word);
        let digits = [digit(SMALL, byte >> 4), digit(SMALL, byte)];
        write_tail(out, &mut written, &digits);
    }
    written
}

/// Writes the bytes of hexadecimal digits into `out`, or gives false for a wrong text.
pub(crate) fn hex_decode_words(text: &[u8], out: &mut [u64]) -> bool {
    let (twos, rest) = text.as_chunks::<2>();
    if !rest.is_empty() {
        return false;
    }
    let mut target = out.iter_mut();
    for two in twos {
        let [high, low] = two.map(|letter| DIGITS.of(letter));
        if (high | low) & NO_DIGIT != 0 {
            return false;
        }
        put_word(&mut target, high << 4 | low);
    }
    true
}

#[cfg(test)]
mod tests {
    use crate::codes::{
        Alphabet, base64_decoded_length, base64_length, hex_decoded_length, hex_length, to_base64,
        to_hex,
    };

    use super::{base64_decode_words, base64_encode_words, hex_decode_words, hex_encode_words};

    fn words_of(bytes: &[u8]) -> Vec<u64> {
        bytes.iter().map(|byte| u64::from(*byte)).collect()
    }

    // [PRG-30]
    #[test]
    fn word_kernels_match_the_byte_ones() {
        let all: Vec<u8> = (0..=255).collect();
        for count in 0..=all.len() {
            let bytes = all.get(..count).unwrap_or_default();
            let words = words_of(bytes);
            for alphabet in [Alphabet::Usual, Alphabet::OfUrl] {
                let expected = to_base64(bytes, alphabet);
                let mut encoded = vec![0u8; base64_length(count, alphabet)];
                assert_eq!(
                    base64_encode_words(&words, alphabet, &mut encoded),
                    encoded.len()
                );
                assert_eq!(encoded, expected);
                let length = base64_decoded_length(&expected).unwrap();
                let mut decoded = vec![0u64; length];
                assert!(base64_decode_words(&expected, &mut decoded), "{count}");
                assert_eq!(decoded, words);
            }
            let expected = to_hex(bytes);
            let mut encoded = vec![0u8; hex_length(count)];
            assert_eq!(hex_encode_words(&words, &mut encoded), encoded.len());
            assert_eq!(encoded, expected);
            let length = hex_decoded_length(&expected).unwrap();
            let mut decoded = vec![0u64; length];
            assert!(hex_decode_words(&expected, &mut decoded), "{count}");
            assert_eq!(decoded, words);
        }
    }

    // [PRG-30]
    #[test]
    fn word_kernels_reject_wrong_texts() {
        for wrong in ["A", "AB", "AAB", "+A-A", "AA=", "AAA=A", "=AAA", "A A="] {
            let mut out = vec![0u64; base64_length(wrong.len(), Alphabet::Usual)];
            assert!(!base64_decode_words(wrong.as_bytes(), &mut out), "{wrong}");
        }
        for wrong in ["0", "0g", "zz", "0 0"] {
            let mut out = vec![0u64; 4];
            assert!(!hex_decode_words(wrong.as_bytes(), &mut out), "{wrong}");
        }
    }
}
