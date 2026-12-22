//! The content of a diagnostic.

use asterion_span::{Anchor, FileId, ItemId, NodeId, Span};
use asterion_spec::SpecRule;

use crate::Difference;

/// Where something is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Location {
    /// A range of text. Only for the lexer and parser, which run again whenever the text changes.
    Text(Span),
    /// A node, whose position is looked up when the diagnostic is shown (PAT-12).
    Node(Anchor),
}

impl Location {
    /// A node inside a declaration.
    #[must_use]
    pub const fn node(item: ItemId, node: NodeId) -> Self {
        Self::Node(Anchor { item, node })
    }
}

/// A remark about a second place that helps to understand the problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// The place.
    pub location: Location,
    /// What happened there, such as "first used here".
    pub message: String,
}

/// A change of the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// Replaces the text at one place.
    Replace {
        /// What to replace.
        location: Location,
        /// The new text.
        replacement: String,
    },
    /// Imports a module. If the file does that already, the name is added there.
    Import {
        /// The file that imports it.
        file: FileId,
        /// The path of the module, such as `std/http`.
        path: String,
        /// The name that comes with it, as in `with Route`.
        name: Option<String>,
    },
    /// Takes a name out of an import, and the whole import if it was the only one.
    DropImported(Location),
}

/// A change that solves the problem and that an editor can apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    /// Message of the hint, e.g. "Did you mean 'side'?"
    pub message: String,
    /// Suggested edits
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
    hints: Vec<Hint>,
    difference: Option<Box<Difference>>,
    is_once: bool,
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
            hints: Vec::new(),
            difference: None,
            is_once: false,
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

    /// Shows what is needed and what there is under each other, with the parts that differ
    /// marked.
    #[must_use]
    pub fn difference(mut self, difference: Difference) -> Self {
        self.difference = Some(Box::new(difference));
        self
    }

    /// Says that one report with this message is enough for a file, because one change solves the
    /// problem everywhere in it, as an import does.
    #[must_use]
    pub fn once(mut self) -> Self {
        self.is_once = true;
        self
    }

    /// Whether one report with this message is enough for a file.
    #[must_use]
    pub fn is_once(&self) -> bool {
        self.is_once
    }

    /// Suggests a change.
    #[must_use]
    pub fn hint(mut self, hint: Hint) -> Self {
        self.hints.push(hint);
        self
    }

    /// The rule of the specification behind this report. Internal compiler errors have none.
    #[must_use]
    pub fn rule(&self) -> Option<SpecRule> {
        self.rule
    }

    /// The place of the problem.
    #[must_use]
    pub fn location(&self) -> Location {
        self.location
    }

    /// The problem in one sentence.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Other places that matter.
    #[must_use]
    pub fn labels(&self) -> &[Label] {
        &self.labels
    }

    /// Background information.
    #[must_use]
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// What is needed and what there is, if the message compares them.
    #[must_use]
    pub fn compared(&self) -> Option<&Difference> {
        self.difference.as_deref()
    }

    /// Suggested changes.
    #[must_use]
    pub fn hints(&self) -> &[Hint] {
        &self.hints
    }
}
