//! Errors found while reading a file.

use asterion_diag::{Edit, Fix, Hint, Location, Report};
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
    /// Whether the message of the error says it already.
    pub said: Said,
}

/// Whether the message of an error says what a change of the text does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// It does, so that only an editor needs the words of the change, as an entry to choose.
    InMessage,
    /// The words of the change are shown under it.
    Below,
}

impl SyntaxFix {
    /// The change of the text at `range` to `meant`, which the message of the error says.
    pub(crate) fn to(meant: &str, range: TextRange) -> Self {
        Self {
            message: format!("change it to `{meant}`"),
            range,
            text: meant.to_owned(),
            said: Said::InMessage,
        }
    }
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
        let edit = Edit::Replace {
            location: place(fix.range),
            replacement: fix.text.clone(),
        };
        let message = fix.message.clone();
        match fix.said {
            Said::InMessage => report.fix(Fix::new(message, edit)),
            Said::Below => report.hint(Hint {
                message,
                edits: vec![edit],
            }),
        }
    }
}
