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
        /// The path of the module, such as `std/net/http`.
        path: String,
        /// The name that comes with it, as in `with Route`.
        name: Option<String>,
    },
    /// Takes a name out of an import, and the whole import if it was the only one.
    DropImported(Location),
    /// Writes text directly before or after a place.
    Insert {
        /// The place.
        location: Location,
        /// On which side of it.
        side: Edge,
        /// The new text.
        text: String,
    },
    /// Writes something directly after code that is one value, such as `.display()`. The code gets
    /// parentheses if it needs them, as in `(a + b).display()`.
    Follow {
        /// The code.
        location: Location,
        /// What follows it.
        text: String,
    },
    /// Gives a name inside of a place another one. In `Point { x }`, the field keeps its name.
    Rename {
        /// A place with the name in it, such as a call. The last one counts.
        location: Location,
        /// The name.
        from: String,
        /// The new name.
        to: String,
    },
    /// Gives a field that a record or a pattern names another name. In `Point { x }`, the value keeps its name.
    RenameField {
        /// A place with the name in it. The last one counts.
        location: Location,
        /// The name.
        from: String,
        /// The new name.
        to: String,
    },
    /// Adds effects to those that a function or closure says, or makes it say them.
    Effects {
        /// The function, or a place in its head.
        function: Location,
        /// The effects, such as `Fail[String]`.
        effects: Vec<String>,
    },
    /// Adds arms to a `match`, or clauses to a `handle`.
    Arms {
        /// The whole `match` or `handle`.
        location: Location,
        /// Each of them, such as `None => todo()`.
        arms: Vec<String>,
    },
    /// Adds a trait to what a type derives.
    Derive {
        /// The name of the type.
        location: Location,
        /// The trait.
        name: String,
    },
    /// Adds traits to those that a type parameter has to implement.
    Bounds {
        /// The name of the type parameter where it is declared.
        location: Location,
        /// The traits.
        names: Vec<String>,
    },
    /// Writes a call of `resume` at the end of a clause as the value alone (EFF-14).
    Answer {
        /// The call.
        location: Location,
        /// Whether the operation can fail, so that the call has a `Result`.
        can_fail: bool,
    },
    /// Adds fields to a record.
    Fields {
        /// The whole record.
        location: Location,
        /// Each of them, such as `x: todo()`.
        fields: Vec<String>,
    },
}

impl Edit {
    /// The place that it is about, or `None` for an import, which has no place yet.
    #[must_use]
    pub fn location(&self) -> Option<Location> {
        match self {
            Self::Replace { location, .. }
            | Self::DropImported(location)
            | Self::Insert { location, .. }
            | Self::Follow { location, .. }
            | Self::Answer { location, .. }
            | Self::Rename { location, .. }
            | Self::RenameField { location, .. }
            | Self::Effects {
                function: location, ..
            }
            | Self::Arms { location, .. }
            | Self::Derive { location, .. }
            | Self::Bounds { location, .. }
            | Self::Fields { location, .. } => Some(*location),
            Self::Import { .. } => None,
        }
    }
}

/// A side of a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// Before it.
    Before,
    /// After it.
    After,
}

/// A change that solves the problem and that an editor can apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    /// Message of the hint, e.g. "Did you mean 'side'?"
    pub message: String,
    /// Suggested edits
    pub edits: Vec<Edit>,
}

/// A change that solves the problem, for a message whose text says already what to do. Only an
/// editor shows it, as an entry to choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    /// What it does, such as "add `Console` to the effects of `main`".
    pub title: String,
    /// The changes.
    pub edits: Vec<Edit>,
    /// What it is called for all messages of this kind in a file, such as "remove all unused
    /// imports", if doing all of them is safe.
    pub all: Option<String>,
}

impl Fix {
    /// A change with one edit.
    pub fn new(title: impl Into<String>, edit: Edit) -> Self {
        Self {
            title: title.into(),
            edits: vec![edit],
            all: None,
        }
    }

    /// Another name for one that is misspelled.
    pub fn rename(location: Location, from: impl Into<String>, to: impl Into<String>) -> Self {
        let to = to.into();
        Self::new(
            format!("change it to `{to}`"),
            Edit::Rename {
                location,
                from: from.into(),
                to,
            },
        )
    }

    /// Another name for a field that is misspelled.
    pub fn rename_field(
        location: Location,
        from: impl Into<String>,
        to: impl Into<String>,
    ) -> Self {
        let to = to.into();
        Self::new(
            format!("change it to `{to}`"),
            Edit::RenameField {
                location,
                from: from.into(),
                to,
            },
        )
    }

    /// Says that it can be done for every message of this kind at once, and what that is called.
    #[must_use]
    pub fn for_all(mut self, title: impl Into<String>) -> Self {
        self.all = Some(title.into());
        self
    }

    /// Adds another edit.
    #[must_use]
    pub fn and(mut self, edit: Edit) -> Self {
        self.edits.push(edit);
        self
    }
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
    fixes: Vec<Fix>,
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
            fixes: Vec::new(),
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

    /// Adds a change that an editor offers.
    #[must_use]
    pub fn fix(mut self, fix: Fix) -> Self {
        self.fixes.push(fix);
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

    /// Changes that an editor offers besides those of the hints.
    #[must_use]
    pub fn fixes(&self) -> &[Fix] {
        &self.fixes
    }
}
