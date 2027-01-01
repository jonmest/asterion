//! Reversing text and changing the case of its letters.

use crate::text::base;

/// Whether the bytes are all ASCII, and one of them is a lowercase letter.
#[inline]
fn ascii_lower_present(bytes: &[u8]) -> Option<bool> {
    let mut changes = false;
    for &byte in bytes {
        if !byte.is_ascii() {
            return None;
        }
        if byte.is_ascii_lowercase() {
            changes = true;
        }
    }
    Some(changes)
}

/// Whether the bytes are all ASCII, and one of them is an uppercase letter.
#[inline]
fn ascii_upper_present(bytes: &[u8]) -> Option<bool> {
    let mut changes = false;
    for &byte in bytes {
        if !byte.is_ascii() {
            return None;
        }
        if byte.is_ascii_uppercase() {
            changes = true;
        }
    }
    Some(changes)
}

/// The text in capital letters, by the rules of Unicode that do not depend on a language. A text that
/// is in capital letters already is shared, and not copied.
#[must_use]
pub fn to_upper(text: u64) -> u64 {
    let bytes = base::bytes(text);
    if let Some(changes) = ascii_lower_present(bytes) {
        if !changes {
            return base::shared(text);
        }
        return base::with_bytes(bytes.len(), |out| {
            for (target, source) in out.iter_mut().zip(bytes) {
                *target = source.to_ascii_uppercase();
            }
        });
    }
    let source = base::as_str(text);
    let upper = source.to_uppercase();
    if upper == source {
        base::shared(text)
    } else {
        base::new(&upper)
    }
}

/// The text in small letters, by the rules of Unicode that do not depend on a language. A text that
/// is in small letters already is shared, and not copied.
#[must_use]
pub fn to_lower(text: u64) -> u64 {
    let bytes = base::bytes(text);
    if let Some(changes) = ascii_upper_present(bytes) {
        if !changes {
            return base::shared(text);
        }
        return base::with_bytes(bytes.len(), |out| {
            for (target, source) in out.iter_mut().zip(bytes) {
                *target = source.to_ascii_lowercase();
            }
        });
    }
    let source = base::as_str(text);
    let lower = source.to_lowercase();
    if lower == source {
        base::shared(text)
    } else {
        base::new(&lower)
    }
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{to_lower, to_upper};
    use crate::text::base;

    // [TYP-62]
    #[test]
    fn case_changes_follow_unicode_without_a_language() {
        for (input, upper, lower) in [
            ("abc", "ABC", "abc"),
            ("ß", "SS", "ß"),
            ("é", "É", "é"),
            ("aBc", "ABC", "abc"),
        ] {
            let text = base::new(input);
            let changed = to_upper(text);
            assert_eq!(base::string(changed), upper);
            let changed_lower = to_lower(text);
            assert_eq!(base::string(changed_lower), lower);
            for object in [text, changed, changed_lower] {
                objects::release(object);
            }
        }
    }

    // [TYP-62]
    #[test]
    fn text_in_the_case_that_is_asked_for_is_not_copied() {
        let small = base::new("small 123");
        let same = to_lower(small);
        assert_eq!(same, small);
        let upper = to_upper(small);
        assert_ne!(upper, small);
        assert_eq!(base::string(upper), "SMALL 123");
        for object in [small, same, upper] {
            objects::release(object);
        }

        let big = base::new("BIG 123");
        let same = to_upper(big);
        assert_eq!(same, big);
        let lower = to_lower(big);
        assert_ne!(lower, big);
        assert_eq!(base::string(lower), "big 123");
        for object in [big, same, lower] {
            objects::release(object);
        }

        let text = base::new("é");
        let same = to_lower(text);
        assert_eq!(same, text);
        for object in [text, same] {
            objects::release(object);
        }
    }
}
