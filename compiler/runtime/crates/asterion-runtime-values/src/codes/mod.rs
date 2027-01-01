//! Bytes written as text, and read again: base64, digits of base 16, the `%` codes of addresses, and the
//! escapes of HTML. Each is a loop over a slice of bytes, whatever the bytes of a program lie in.

mod into;
mod kernels;

pub(crate) use into::{html_escaped_into, percent_decoded_into, percent_encoded_into};
pub(crate) use kernels::{
    base64_decode_words, base64_encode_words, hex_decode_words, hex_encode_words,
};

/// The letters of base64 for each six bits (RFC 4648), and those for addresses and names of files.
const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const LETTERS_OF_URL: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// The two alphabets of base64.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alphabet {
    /// With `+` and `/`, and with `=` at the end, so that the text is a multiple of four long.
    Usual,
    /// With `-` and `_`, and without `=`.
    OfUrl,
}

/// The letter for the lowest six bits.
fn letter(letters: &[u8; 64], bits: u32) -> u8 {
    let place = usize::try_from(bits & 63).unwrap_or_default();
    letters.get(place).copied().unwrap_or_default()
}

/// Writes bytes into a buffer that has room for them.
fn put<const COUNT: usize>(target: &mut std::slice::IterMut<'_, u8>, bytes: [u8; COUNT]) -> usize {
    let mut written = 0usize;
    for byte in bytes {
        if let Some(place) = target.next() {
            *place = byte;
            written = written.saturating_add(1);
        }
    }
    written
}

/// How many bytes the base64 text of `count` bytes has.
#[must_use]
pub fn base64_length(count: usize, alphabet: Alphabet) -> usize {
    let full = count / 3 * 4;
    match count % 3 {
        0 => full,
        1 if alphabet == Alphabet::OfUrl => full + 2,
        1 => full + 4,
        _ if alphabet == Alphabet::OfUrl => full + 3,
        _ => full + 4,
    }
}

/// Writes the base64 text of `count` bytes from `bytes` into `out`, which has room for
/// [`base64_length`] bytes, and gives how many bytes it wrote.
pub fn base64_into<I: Iterator<Item = u8>>(
    mut bytes: I,
    count: usize,
    alphabet: Alphabet,
    out: &mut [u8],
) -> usize {
    let letters = match alphabet {
        Alphabet::Usual => LETTERS,
        Alphabet::OfUrl => LETTERS_OF_URL,
    };
    let mut target = out.iter_mut();
    let mut written = 0usize;
    for _ in 0..count / 3 {
        let first = bytes.next().unwrap_or_default();
        let second = bytes.next().unwrap_or_default();
        let third = bytes.next().unwrap_or_default();
        let bits = u32::from_be_bytes([0, first, second, third]);
        let digits = [18, 12, 6, 0].map(|shift| letter(letters, bits >> shift));
        written = written.saturating_add(put(&mut target, digits));
    }
    match count % 3 {
        1 => {
            let first = bytes.next().unwrap_or_default();
            let bits = u32::from(first) << 4;
            let two = [letter(letters, bits >> 6), letter(letters, bits)];
            written = written.saturating_add(put(&mut target, two));
            if alphabet == Alphabet::Usual {
                written = written.saturating_add(put(&mut target, *b"=="));
            }
        }
        2 => {
            let first = bytes.next().unwrap_or_default();
            let second = bytes.next().unwrap_or_default();
            let bits = u32::from_be_bytes([0, 0, first, second]) << 2;
            let three = [12, 6, 0].map(|shift| letter(letters, bits >> shift));
            written = written.saturating_add(put(&mut target, three));
            if alphabet == Alphabet::Usual {
                written = written.saturating_add(put(&mut target, *b"="));
            }
        }
        _ => {}
    }
    written
}

/// The bytes in base64.
#[must_use]
pub fn to_base64(bytes: &[u8], alphabet: Alphabet) -> Vec<u8> {
    let length = base64_length(bytes.len(), alphabet);
    let mut text = vec![0u8; length];
    let _ = base64_into(bytes.iter().copied(), bytes.len(), alphabet, &mut text);
    text
}

/// Where decoded bytes go.
pub trait BytesOut {
    /// Adds one byte.
    fn push(&mut self, byte: u8);
}

impl BytesOut for Vec<u8> {
    fn push(&mut self, byte: u8) {
        Vec::push(self, byte);
    }
}

/// What a letter has beside its six bits if only the usual alphabet has it, and if only the other one does.
/// Every other character has both, and so have letters of both alphabets that are put together.
const ONLY_USUAL: u8 = 64;
const ONLY_OF_URL: u8 = 128;
const NEITHER: u8 = ONLY_USUAL | ONLY_OF_URL;

/// The six bits of a letter of base64, and which alphabet has it.
const fn bits_of(letter: u8) -> u8 {
    match letter {
        b'A'..=b'Z' => letter - b'A',
        b'a'..=b'z' => letter - b'a' + 26,
        b'0'..=b'9' => letter - b'0' + 52,
        b'+' => 62 | ONLY_USUAL,
        b'/' => 63 | ONLY_USUAL,
        b'-' => 62 | ONLY_OF_URL,
        b'_' => 63 | ONLY_OF_URL,
        _ => NEITHER,
    }
}

/// The value of a digit of base 16 in small or capital letters, or [`NO_DIGIT`].
const fn value_of(digit: u8) -> u8 {
    match digit {
        b'0'..=b'9' => digit - b'0',
        b'a'..=b'f' => digit - b'a' + 10,
        b'A'..=b'F' => digit - b'A' + 10,
        _ => NO_DIGIT,
    }
}

const NO_DIGIT: u8 = 16;

/// What a function gives for each byte. Looking it up takes the same time for every byte, while the processor
/// guesses wrong which of the cases comes next.
struct Table([u8; 256]);

impl Table {
    const fn new(kind: Kind) -> Self {
        let mut values = [0; 256];
        let mut rest: &mut [u8] = &mut values;
        let mut byte: u8 = 0;
        while let [place, after @ ..] = rest {
            *place = match kind {
                Kind::Base64 => bits_of(byte),
                Kind::Digits => value_of(byte),
            };
            rest = after;
            byte = byte.wrapping_add(1);
        }
        Self(values)
    }

    fn of(&self, byte: u8) -> u8 {
        self.0.get(usize::from(byte)).copied().unwrap_or_default()
    }
}

/// What a [`Table`] is for.
#[derive(Clone, Copy)]
enum Kind {
    Base64,
    Digits,
}

static BITS: Table = Table::new(Kind::Base64);
static DIGITS: Table = Table::new(Kind::Digits);

/// How many bytes a base64 text stands for, or `None` if its fill and length cannot be right.
#[must_use]
pub fn base64_decoded_length(text: &[u8]) -> Option<usize> {
    let letters = without_fill(text)?;
    let (fours, rest) = letters.as_chunks::<4>();
    let extra = match rest.len() {
        0 => 0,
        2 => 1,
        3 => 2,
        _ => return None,
    };
    Some(fours.len() * 3 + extra)
}

/// The bytes of a text in either alphabet of base64, with or without `=` at its end. False for every
/// other text: one with letters of both alphabets, or with bits at its end that no byte has.
pub fn base64_decode<O: BytesOut + ?Sized>(text: &[u8], out: &mut O) -> bool {
    let Some(letters) = without_fill(text) else {
        return false;
    };
    let mut seen = 0u8;
    let (fours, rest) = letters.as_chunks::<4>();
    for four in fours {
        let values = four.map(|letter| {
            let value = BITS.of(letter);
            seen |= value;
            value & 63
        });
        if seen & NEITHER == NEITHER {
            return false;
        }
        let [first, second, third] = joined(values);
        out.push(first);
        out.push(second);
        out.push(third);
    }
    if rest.is_empty() {
        return seen & NEITHER != NEITHER;
    }
    if rest.len() == 1 {
        return false;
    }
    let mut last = [0; 4];
    for (place, letter) in last.iter_mut().zip(rest) {
        let value = BITS.of(*letter);
        seen |= value;
        *place = value & 63;
    }
    if seen & NEITHER == NEITHER {
        return false;
    }
    let [first, second, third] = joined(last);
    // The bits that no byte has are 0.
    let is_right = match rest.len() {
        2 => second == 0,
        3 => third == 0,
        _ => false,
    };
    if !is_right {
        return false;
    }
    out.push(first);
    if rest.len() == 3 {
        out.push(second);
    }
    true
}

/// The bytes of a text in either alphabet of base64, with or without `=` at its end. `None` for every other
/// text: one with letters of both alphabets, or with bits at its end that no byte has.
#[must_use]
pub fn from_base64(text: &[u8]) -> Option<Vec<u8>> {
    let length = base64_decoded_length(text)?;
    let mut bytes = Vec::with_capacity(length);
    base64_decode(text, &mut bytes).then_some(bytes)
}

/// The three bytes of four letters, given by their six bits.
fn joined(values: [u8; 4]) -> [u8; 3] {
    let bits = values
        .iter()
        .fold(0, |bits, value| bits << 6 | u32::from(value & 63));
    let [_, first, second, third] = bits.to_be_bytes();
    [first, second, third]
}

/// The text without its `=`, which fill it up to a multiple of four.
fn without_fill(text: &[u8]) -> Option<&[u8]> {
    let Some(letters) = text.strip_suffix(b"=") else {
        return Some(text);
    };
    if !text.len().is_multiple_of(4) {
        return None;
    }
    Some(letters.strip_suffix(b"=").unwrap_or(letters))
}

/// The digit of base 16 for the lowest four bits.
fn digit(digits: &[u8; 16], bits: u8) -> u8 {
    digits
        .get(usize::from(bits & 15))
        .copied()
        .unwrap_or_default()
}

const SMALL: &[u8; 16] = b"0123456789abcdef";
const CAPITAL: &[u8; 16] = b"0123456789ABCDEF";

/// How many bytes the hexadecimal text of `count` bytes has.
#[must_use]
pub fn hex_length(count: usize) -> usize {
    count.saturating_mul(2)
}

/// Writes the small hexadecimal digits of `count` bytes from `bytes` into `out`, which has room for
/// [`hex_length`] bytes, and gives how many bytes it wrote.
pub fn hex_into<I: Iterator<Item = u8>>(mut bytes: I, count: usize, out: &mut [u8]) -> usize {
    let mut target = out.iter_mut();
    let mut written = 0usize;
    for _ in 0..count {
        let Some(byte) = bytes.next() else {
            break;
        };
        let pair = [digit(SMALL, byte >> 4), digit(SMALL, byte)];
        written = written.saturating_add(put(&mut target, pair));
    }
    written
}

/// The bytes as digits of base 16 in small letters, two for each.
#[must_use]
pub fn to_hex(bytes: &[u8]) -> Vec<u8> {
    let length = hex_length(bytes.len());
    let mut text = vec![0u8; length];
    let _ = hex_into(bytes.iter().copied(), bytes.len(), &mut text);
    text
}

/// How many bytes hexadecimal digits stand for, or `None` if there are not an even number of them.
#[must_use]
pub fn hex_decoded_length(text: &[u8]) -> Option<usize> {
    let (twos, rest) = text.as_chunks::<2>();
    rest.is_empty().then_some(twos.len())
}

/// Writes the bytes that hexadecimal digits stand for into `out`. False for every other text.
pub fn hex_decode<O: BytesOut + ?Sized>(text: &[u8], out: &mut O) -> bool {
    let (twos, rest) = text.as_chunks::<2>();
    if !rest.is_empty() {
        return false;
    }
    for two in twos {
        let [high, low] = two.map(|letter| DIGITS.of(letter));
        if (high | low) & NO_DIGIT != 0 {
            return false;
        }
        out.push(high << 4 | low);
    }
    true
}

/// The bytes that such digits stand for, in small or capital letters. `None` for every other text.
#[must_use]
pub fn from_hex(text: &[u8]) -> Option<Vec<u8>> {
    let length = hex_decoded_length(text)?;
    let mut bytes = Vec::with_capacity(length);
    hex_decode(text, &mut bytes).then_some(bytes)
}

/// One bit for each of the characters below 128, in two halves.
struct Signs {
    low: u64,
    high: u64,
}

impl Signs {
    /// Letters of English, digits, and these.
    fn plain_and(signs: &[u8]) -> Self {
        const LOW: u64 = 0x03ff_0000_0000_0000;
        const HIGH: u64 = 0x07ff_fffe_07ff_fffe;
        let mut stays = Self {
            low: LOW,
            high: HIGH,
        };
        for &sign in signs {
            match sign {
                0..=63 => stays.low |= 1 << sign,
                64..=127 => stays.high |= 1 << (sign - 64),
                _ => {}
            }
        }
        stays
    }

    fn has(&self, byte: u8) -> bool {
        match byte {
            0..=63 => self.low >> byte & 1 == 1,
            64..=127 => self.high >> (byte - 64) & 1 == 1,
            _ => false,
        }
    }
}

/// The text, where each byte is `%` and two digits that is no letter of English, no digit, and none of `signs`.
/// `None` if that changes nothing.
#[must_use]
pub fn percent_encoded(text: &[u8], signs: &[u8]) -> Option<Vec<u8>> {
    let stays = Signs::plain_and(signs);
    let first = text.iter().position(|byte| !stays.has(*byte))?;
    let (before, rest) = text.split_at_checked(first)?;
    let mut encoded = Vec::with_capacity(text.len() + rest.len());
    encoded.extend_from_slice(before);
    for byte in rest {
        if stays.has(*byte) {
            encoded.push(*byte);
        } else {
            encoded.extend_from_slice(&[b'%', digit(CAPITAL, byte >> 4), digit(CAPITAL, *byte)]);
        }
    }
    Some(encoded)
}

/// The bytes that a text with `%` codes stands for, and with `plus` for each `+`. A `%` without two digits after
/// it stays as it is. `None` if that changes nothing.
#[must_use]
pub fn percent_decoded(text: &[u8], plus: u8) -> Option<Vec<u8>> {
    let first = text
        .iter()
        .position(|byte| *byte == b'%' || *byte == b'+' && plus != b'+')?;
    let (before, mut rest) = text.split_at_checked(first)?;
    let mut decoded = Vec::with_capacity(text.len());
    decoded.extend_from_slice(before);
    while let [byte, after @ ..] = rest {
        rest = after;
        match (byte, after) {
            (b'%', [high, low, after @ ..]) if (DIGITS.of(*high) | DIGITS.of(*low)) < NO_DIGIT => {
                decoded.push(DIGITS.of(*high) << 4 | DIGITS.of(*low));
                rest = after;
            }
            (b'+', _) => decoded.push(plus),
            _ => decoded.push(*byte),
        }
    }
    Some(decoded)
}

/// What a character is in HTML, if it means something there.
fn html_escape(byte: u8) -> Option<&'static [u8]> {
    match byte {
        b'&' => Some(b"&amp;"),
        b'<' => Some(b"&lt;"),
        b'>' => Some(b"&gt;"),
        b'"' => Some(b"&quot;"),
        b'\'' => Some(b"&#39;"),
        _ => None,
    }
}

/// Which bytes mean something in HTML.
struct Special([bool; 256]);

impl Special {
    /// The table, in which only `&`, `<`, `>`, `"`, and `'` are true.
    const fn new() -> Self {
        let mut values = [false; 256];
        let mut rest: &mut [bool] = &mut values;
        let mut byte: u8 = 0;
        while let [place, after @ ..] = rest {
            *place = matches!(byte, b'&' | b'<' | b'>' | b'"' | b'\'');
            rest = after;
            byte = byte.wrapping_add(1);
        }
        Self(values)
    }

    fn has(&self, byte: u8) -> bool {
        self.0.get(usize::from(byte)).copied().unwrap_or(false)
    }
}

static SPECIAL: Special = Special::new();

/// The text without the characters that mean something in HTML. `None` if that changes nothing.
#[must_use]
pub fn html_escaped(text: &[u8]) -> Option<Vec<u8>> {
    let first = text.iter().position(|byte| SPECIAL.has(*byte))?;
    let mut escaped = Vec::with_capacity(text.len() + text.len() / 4 + 16);
    escaped.extend_from_slice(text.get(..first).unwrap_or_default());
    let mut plain = first;
    for (offset, byte) in text.get(first..).unwrap_or_default().iter().enumerate() {
        let place = first.saturating_add(offset);
        if *byte > b'>' {
            continue;
        }
        if let Some(escape) = html_escape(*byte) {
            escaped.extend_from_slice(text.get(plain..place).unwrap_or_default());
            escaped.extend_from_slice(escape);
            plain = place.saturating_add(1);
        }
    }
    escaped.extend_from_slice(text.get(plain..).unwrap_or_default());
    Some(escaped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> &str {
        str::from_utf8(bytes).unwrap()
    }

    // [PRG-30]
    #[test]
    fn base64_has_the_letters_of_its_alphabet_and_is_read_in_both() {
        // The examples of RFC 4648.
        for (bytes, written) in [
            ("", ""),
            ("f", "Zg=="),
            (concat!("f", "o"), "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            let usual = to_base64(bytes.as_bytes(), Alphabet::Usual);
            assert_eq!(text(&usual), written);
            let bare = to_base64(bytes.as_bytes(), Alphabet::OfUrl);
            assert_eq!(text(&bare), written.trim_end_matches('='));
            for one in [usual, bare] {
                assert_eq!(from_base64(&one).as_deref(), Some(bytes.as_bytes()));
            }
        }
        let all: Vec<u8> = (0..=255).collect();
        for alphabet in [Alphabet::Usual, Alphabet::OfUrl] {
            for count in 0..all.len() {
                let bytes = &all[count..];
                assert_eq!(from_base64(&to_base64(bytes, alphabet)).unwrap(), bytes);
            }
        }
        assert_eq!(to_base64(&[255, 254], Alphabet::OfUrl), b"__4");
        assert_eq!(to_base64(&[255, 254], Alphabet::Usual), b"//4=");
    }

    // [PRG-30]
    #[test]
    fn the_written_length_is_the_room_that_encoders_need() {
        for input in ["", "f", "f\u{6f}", "foo", "food", "fooba", "foobar"] {
            let bytes = input.as_bytes();
            for alphabet in [Alphabet::Usual, Alphabet::OfUrl] {
                let expected = to_base64(bytes, alphabet);
                let mut out = vec![0u8; base64_length(bytes.len(), alphabet)];
                assert_eq!(
                    base64_into(bytes.iter().copied(), bytes.len(), alphabet, &mut out),
                    out.len()
                );
                assert_eq!(out, expected);
                assert_eq!(base64_decoded_length(&out), Some(bytes.len()));
            }
            let mut hex = vec![0u8; hex_length(bytes.len())];
            assert_eq!(
                hex_into(bytes.iter().copied(), bytes.len(), &mut hex),
                hex.len()
            );
            assert_eq!(hex, to_hex(bytes));
            assert_eq!(hex_decoded_length(&hex), Some(bytes.len()));
        }
    }

    // [PRG-30]
    #[test]
    fn what_is_no_base64_is_none() {
        for wrong in [
            "A",
            "AAAAA",
            "AB",
            "AAB",
            "+A-A",
            "/w_w",
            "AA=",
            "A===",
            "=",
            "====",
            "AA==AA==",
            "A A=",
            "AAA\u{e9}",
            "AAA=A",
            "=AAA",
        ] {
            assert_eq!(from_base64(wrong.as_bytes()), None, "{wrong}");
        }
    }

    // [PRG-30]
    #[test]
    fn digits_of_base_16_go_both_ways() {
        let all: Vec<u8> = (0..=255).collect();
        let digits = to_hex(&all);
        assert!(digits.starts_with(b"000102") && digits.ends_with(b"fdfeff"));
        assert_eq!(from_hex(&digits), Some(all.clone()));
        assert_eq!(from_hex(&digits.to_ascii_uppercase()), Some(all));
        assert_eq!(from_hex(b"0"), None);
        for wrong in 0..=255u8 {
            let is_digit = wrong.is_ascii_hexdigit();
            assert_eq!(from_hex(&[b'0', wrong]).is_some(), is_digit);
            assert_eq!(from_hex(&[wrong, b'0']).is_some(), is_digit);
        }
    }

    // [PRG-107]
    #[test]
    fn a_percent_code_stands_for_a_byte() {
        for byte in 0..128u8 {
            let one = [byte];
            let stays = byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte);
            assert_eq!(percent_encoded(&one, b"-_.~").is_none(), stays);
        }
        let encoded = percent_encoded("tea & \u{e9}".as_bytes(), b"").unwrap();
        assert_eq!(text(&encoded), "tea%20%26%20%C3%A9");
        assert_eq!(
            percent_decoded(&encoded, b'+').unwrap(),
            "tea & \u{e9}".as_bytes()
        );
        assert_eq!(percent_decoded(b"a+b", b'+'), None);
        for (written, plus, read) in [
            (&b"a+b%2B"[..], b' ', &b"a b+"[..]),
            (b"%", b'+', b"%"),
            (b"%4", b'+', b"%4"),
            (b"%4g%zz%%41", b'+', b"%4g%zz%A"),
            (b"+%2b%2B", b'+', b"+++"),
        ] {
            assert_eq!(percent_decoded(written, plus).as_deref(), Some(read));
        }
    }

    // [PRG-101]
    #[test]
    fn html_has_escapes_for_what_means_something_in_it() {
        assert_eq!(html_escaped("plain \u{e9} text; 1 = 1".as_bytes()), None);
        let escaped = html_escaped(b"<a href=\"x\">'&amp;'</a>").unwrap();
        assert_eq!(
            text(&escaped),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;amp;&#39;&lt;/a&gt;"
        );
        assert_eq!(
            html_escaped(b"&<>\"'").unwrap(),
            b"&amp;&lt;&gt;&quot;&#39;"
        );
        assert_eq!(html_escaped(b"plain & more").unwrap(), b"plain &amp; more");
    }
}
