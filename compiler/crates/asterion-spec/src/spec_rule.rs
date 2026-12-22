//! A rule of the specification.

use std::fmt;

use crate::generated::MISTAKES;

/// A rule of the specification, such as `SpecRule::MOD_05`.
///
/// Only the constants generated from `design/spec/` exist, so a diagnostic cannot name a rule that
/// was never written or has been withdrawn (STD-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpecRule {
    pub(crate) id: &'static str,
    pub(crate) text: &'static str,
}

impl SpecRule {
    /// The ID without brackets, such as `MOD-05`.
    #[must_use]
    pub const fn id(self) -> &'static str {
        self.id
    }

    /// The rule as written in the specification, in Markdown.
    #[must_use]
    pub const fn text(self) -> &'static str {
        self.text
    }

    /// The part of `docs/9-mistakes.md` about the rule, in Markdown: a wrong and a right program.
    #[must_use]
    pub fn mistake(self) -> Option<&'static str> {
        let mut mistakes = MISTAKES.iter();
        mistakes.find_map(|&(id, text)| (id == self.id).then_some(text))
    }

    /// Finds a rule by its ID. Case and surrounding brackets do not matter.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        let id = id.trim_start_matches('[').trim_end_matches(']');
        Self::ALL
            .iter()
            .copied()
            .find(|rule| rule.id.eq_ignore_ascii_case(id))
    }
}

impl fmt::Display for SpecRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::SpecRule;

    #[test]
    fn rules_are_found_by_id() {
        assert_eq!(SpecRule::from_id("MODE-41"), Some(SpecRule::MODE_41));
        assert_eq!(SpecRule::from_id("[mode-41]"), Some(SpecRule::MODE_41));
        assert_eq!(SpecRule::from_id("MODE-12"), None, "withdrawn");
        assert_eq!(SpecRule::MODE_41.to_string(), "MODE-41");
        assert!(SpecRule::MODE_41.text().contains("kept"));
        assert!(SpecRule::MODE_41.mistake().is_none());
        assert!(SpecRule::EFF_06.mistake().is_some());
    }
}
