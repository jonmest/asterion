//! What completion offers.

/// Something that can be written at a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The name, as it is written.
    pub label: String,
    /// What it is.
    pub kind: CandidateKind,
    /// The declaration as it is written, or the type of a variable.
    pub detail: String,
    /// Its doc comment, without the `///`.
    pub doc: String,
    /// What is written for it, if that is more than its name: `http.request` for `request`.
    pub written: Option<String>,
    /// The import that the file needs for it, if it does not have it yet.
    pub import: Option<NewImport>,
}

/// An import of a module, or of a name with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewImport {
    /// The path of the module, such as `std/net/http`.
    pub path: String,
    /// The name that comes with it, as in `with Route`.
    pub name: Option<String>,
}

impl Candidate {
    pub(crate) fn module(label: String, path: &str) -> Self {
        Self {
            label,
            kind: CandidateKind::Module,
            detail: format!("import {path}"),
            doc: String::new(),
            written: None,
            import: None,
        }
    }
}

/// What a [`Candidate`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateKind {
    /// A variable or parameter.
    Variable,
    /// A function.
    Function,
    /// A field of a record.
    Field,
    /// A variant of a sum type.
    Variant,
    /// An operation of an effect.
    Operation,
    /// A type.
    Type,
    /// A trait.
    Trait,
    /// An effect.
    Effect,
    /// A top-level `let`.
    Value,
    /// An imported module.
    Module,
}

/// Candidates without two of the same name: the first one counts.
#[derive(Default)]
pub(crate) struct Found {
    pub(crate) all: Vec<Candidate>,
}

impl Found {
    pub(crate) fn add(&mut self, candidate: Candidate) {
        if !self.all.iter().any(|found| found.label == candidate.label) {
            self.all.push(candidate);
        }
    }
}
