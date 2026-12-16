//! The content of a diagnostic.

use asterion_span::{Anchor, Span};
use asterion_spec::SpecRule;

/// Where something is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Location {
    /// A range of text. Only for the lexer and parser, which run again whenever the text changes.
    Text(Span),
    /// A node, whose position is looked up when the diagnostic is shown (PAT-12).
    Node(Anchor),
}

/// A remark about a second place that helps to understand the problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// The place.
    pub location: Location,
    /// What happened there, such as "first used here".
    pub message: String,
}

/// Replaces the text at one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// What to replace.
    pub location: Location,
    /// The new text.
    pub replacement: String,
}

/// A change that solves the problem and that an editor can apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    /// What the change does, such as "copy the value first".
    pub message: String,
    /// The edits, which are applied together.
    pub edits: Vec<Edit>,
}

/// What is wrong, where, and how to solve it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    rule: Option<SpecRule>,
    location: Location,
    message: String,
    labels: Vec<Label>,
    notes: Vec<String>,
    fixes: Vec<Fix>,
}

impl Report {
    /// A report about code that `rule` forbids or advises against.
    pub fn new(rule: SpecRule, location: Location, message: impl Into<String>) -> Self {
        Self::with_rule(Some(rule), location, message.into())
    }

    /// Reports about the compiler itself have no rule.
    pub(crate) fn about_compiler(location: Location, message: String) -> Self {
        Self::with_rule(None, location, message)
    }

    fn with_rule(rule: Option<SpecRule>, location: Location, message: String) -> Self {
        Self {
            rule,
            location,
            message,
            labels: Vec::new(),
            notes: Vec::new(),
            fixes: Vec::new(),
        }
    }

    /// Points to a second place.
    #[must_use]
    pub fn label(mut self, location: Location, message: impl Into<String>) -> Self {
        self.labels.push(Label {
            location,
            message: message.into(),
        });
        self
    }

    /// Adds background that does not belong to one place.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// Suggests a change.
    #[must_use]
    pub fn fix(mut self, fix: Fix) -> Self {
        self.fixes.push(fix);
        self
    }

    /// The rule of the specification behind this report. Internal compiler errors have none.
    pub fn rule(&self) -> Option<SpecRule> {
        self.rule
    }

    /// The place of the problem.
    pub fn location(&self) -> Location {
        self.location
    }

    /// The problem in one sentence.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Other places that matter.
    pub fn labels(&self) -> &[Label] {
        &self.labels
    }

    /// Background information.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Suggested changes.
    pub fn fixes(&self) -> &[Fix] {
        &self.fixes
    }
}
