//! Text from bytes that may not be UTF-8, with the replacement that the web uses for the parts that
//! are no character.

use std::str;

use crate::text::base;

/// The bytes of `U+FFFD` in UTF-8.
const REPLACEMENT: &[u8] = "\u{fffd}".as_bytes();

/// A new text with these bytes, with `U+FFFD` for each part that is no UTF-8, as
/// `String::from_utf8_lossy` does.
#[must_use]
pub fn from_bytes_lossy(bytes: &[u8]) -> u64 {
    if let Ok(text) = str::from_utf8(bytes) {
        return base::from_bytes(text.as_bytes());
    }
    let length = length_of(bytes);
    base::with_bytes(length, |out| {
        let mut at = 0;
        let mut place = 0;
        while let Some(rest) = bytes.get(at..) {
            if rest.is_empty() {
                return;
            }
            match str::from_utf8(rest) {
                Ok(valid) => {
                    copy(out, &mut place, valid.as_bytes());
                    return;
                }
                Err(error) => {
                    let valid = error.valid_up_to();
                    copy(out, &mut place, rest.get(..valid).unwrap_or_default());
                    copy(out, &mut place, REPLACEMENT);
                    let invalid = error.error_len().unwrap_or(rest.len() - valid);
                    at = at.saturating_add(valid).saturating_add(invalid);
                }
            }
        }
    })
}

/// How many bytes [`from_bytes_lossy`] makes of these bytes.
fn length_of(bytes: &[u8]) -> usize {
    let mut at = 0;
    let mut length = 0usize;
    while let Some(rest) = bytes.get(at..) {
        if rest.is_empty() {
            break;
        }
        match str::from_utf8(rest) {
            Ok(valid) => {
                length = length.saturating_add(valid.len());
                break;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                length = length
                    .saturating_add(valid)
                    .saturating_add(REPLACEMENT.len());
                let invalid = error.error_len().unwrap_or(rest.len() - valid);
                at = at.saturating_add(valid).saturating_add(invalid);
            }
        }
    }
    length
}

/// Writes `bytes` into `out` at `place`, and moves `place` past them.
fn copy(out: &mut [u8], place: &mut usize, bytes: &[u8]) {
    let end = place.saturating_add(bytes.len());
    if let Some(part) = out.get_mut(*place..end) {
        part.copy_from_slice(bytes);
    }
    *place = end;
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::from_bytes_lossy;
    use crate::text::{base, new};

    // [PRG-16]
    #[test]
    fn lossy_text_matches_the_one_from_the_standard_ways() {
        let cases: [&[u8]; 14] = [
            b"",
            b"plain",
            "é😀".as_bytes(),
            &[0xff],
            &[0xc3],
            &[0xc3, 0xa9, 0xff, b'a'],
            &[0xf0, 0x9f, 0x98, 0x80, 0xf0],
            &[0xc0, 0xc0, 0xc1],
            &[0xed, 0xa0, 0x80],
            &[0x80, 0x80],
            &[0xf4, 0x90, 0x80, 0x80],
            b"te\xffa",
            b"\xf0\x9f\x98\x80\xe2\x82",
            &[0xe2, 0x82, 0xac, 0xf0, 0x9f],
        ];
        for bytes in cases {
            let made = from_bytes_lossy(bytes);
            let expected = new(&String::from_utf8_lossy(bytes));
            assert_eq!(base::bytes(made), base::bytes(expected), "{bytes:?}");
            objects::release(made);
            objects::release(expected);
        }
    }
}
