//! Reversing text and changing the case of its letters.

use crate::text::base;

/// The text with its Unicode scalar values in the opposite order.
#[must_use]
pub fn reverse(text: u64) -> u64 {
    let reversed: String = base::as_str(text).chars().rev().collect();
    base::new(&reversed)
}

/// The text in capital letters, by the rules of Unicode that do not depend on a language.
#[must_use]
pub fn to_upper(text: u64) -> u64 {
    let upper = base::as_str(text).to_uppercase();
    base::new(&upper)
}

/// The text in small letters, by the rules of Unicode that do not depend on a language.
#[must_use]
pub fn to_lower(text: u64) -> u64 {
    let lower = base::as_str(text).to_lowercase();
    base::new(&lower)
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{reverse, to_lower, to_upper};
    use crate::text::base;

    // [TYP-49]
    #[test]
    fn reverse_puts_characters_in_the_opposite_order() {
        let text = base::new("añ😀");
        let reversed = reverse(text);
        assert_eq!(base::string(reversed), "😀ña");
        for object in [text, reversed] {
            objects::release(object);
        }
        let text = base::new("");
        let reversed = reverse(text);
        assert_eq!(base::string(reversed), "");
        for object in [text, reversed] {
            objects::release(object);
        }
    }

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
}
