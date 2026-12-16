//! Errors found while reading a file.

use asterion_diag::{Location, Report};
use asterion_span::{FileId, Span, TextRange};
use asterion_spec::SpecRule;

/// A place where the text does not follow the grammar. It does not know its file, so that parsing
/// depends on nothing but the text (ARC-06).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    /// The rule that the text breaks.
    pub rule: SpecRule,
    /// What is wrong.
    pub message: String,
    /// Where it is.
    pub range: TextRange,
}

impl SyntaxError {
    pub(crate) fn new(rule: SpecRule, range: TextRange, message: impl Into<String>) -> Self {
        Self {
            rule,
            message: message.into(),
            range,
        }
    }

    /// The report about this error in `file`.
    #[must_use]
    pub fn report(&self, file: FileId) -> Report {
        let location = Location::Text(Span {
            file,
            range: self.range,
        });
        Report::new(self.rule, location, self.message.as_str())
    }
}
