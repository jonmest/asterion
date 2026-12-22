//! Errors found while reading a file.

use asterion_diag::{Edit, Hint, Location, Report};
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
    /// What solves it, if that is clear.
    pub fix: Option<SyntaxFix>,
}

/// A change of the text that solves a [`SyntaxError`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxFix {
    /// What to do, in words.
    pub message: String,
    /// What is replaced.
    pub range: TextRange,
    /// The new text there.
    pub text: String,
}

impl SyntaxError {
    pub(crate) fn new(rule: SpecRule, range: TextRange, message: impl Into<String>) -> Self {
        Self {
            rule,
            message: message.into(),
            range,
            fix: None,
        }
    }

    /// The report about this error in `file`.
    #[must_use]
    pub fn report(&self, file: FileId) -> Report {
        let place = |range| Location::Text(Span { file, range });
        let report = Report::new(self.rule, place(self.range), self.message.as_str());
        let Some(fix) = &self.fix else {
            return report;
        };
        report.hint(Hint {
            message: fix.message.clone(),
            edits: vec![Edit::Replace {
                location: place(fix.range),
                replacement: fix.text.clone(),
            }],
        })
    }
}
