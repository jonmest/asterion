//! The variants of the types of the library that the runtime knows by their numbers.

use crate::generated::SHAPES;

/// The name of the variant `number` of a type such as `system/files/kinds FileProblem`. The tests of the
/// runtime compare its numbers with these names, because nothing else sees that a variant was moved.
#[must_use]
pub fn variant(type_name: &str, number: u16) -> Option<&'static str> {
    let variants = SHAPES
        .lines()
        .find_map(|line| line.strip_prefix(type_name)?.strip_prefix(" | "))?;
    let one = variants.split(" | ").nth(usize::from(number))?;
    one.split(' ').next()
}

/// Whether the variant `number` has the name with which the `Debug` text of a value of the runtime begins.
#[must_use]
pub fn is_variant(type_name: &str, number: u16, value: &str) -> bool {
    let name = value
        .split(|one: char| !one.is_alphanumeric())
        .next()
        .unwrap_or_default();
    variant(type_name, number) == Some(name)
}

#[cfg(test)]
mod tests {
    use super::{is_variant, variant};

    // [ARC-18]
    #[test]
    fn a_variant_is_found_by_its_number() {
        assert_eq!(variant("core/result Result", 0), Some("Ok"));
        assert_eq!(variant("core/result Result", 1), Some("Err"));
        assert_eq!(variant("core/result Result", 2), None);
        assert_eq!(variant("core/result Other", 0), None);
        assert!(is_variant("core/option Option", 0, "Some(5)"));
        assert!(!is_variant("core/option Option", 1, "Some(5)"));
    }
}
