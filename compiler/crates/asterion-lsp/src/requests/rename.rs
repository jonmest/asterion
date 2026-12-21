//! The edits of `textDocument/rename`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use asterion_compile::{Compilation, Library, RenamePlan, RenameProblem, RenameTarget};
use serde_json::{Value, json};

use crate::host::Host;
use crate::reply;
use crate::text::{self, Encoding, Range};
use crate::workspace::Workspace;

/// One edit before it is put under its address.
pub(crate) struct RawEdit {
    pub(crate) path: String,
    pub(crate) range: Range,
    pub(crate) text: String,
}

/// Collects the edits of one plan.
pub(crate) fn raw_edits(
    compilation: &Compilation,
    plan: &RenamePlan,
    encoding: Encoding,
) -> Vec<RawEdit> {
    let mut found = Vec::new();
    for edit in &plan.edits {
        let Some((_, source)) = compilation.files.iter().find(|(id, _)| *id == edit.file) else {
            continue;
        };
        found.push(RawEdit {
            path: source.path().to_owned(),
            range: text::range(source.text(), edit.range, encoding),
            text: edit.text.clone(),
        });
    }
    found
}

/// The workspace edit that makes every change of `raw`.
pub(crate) fn answer(workspace: &Workspace, raw: Vec<RawEdit>) -> Value {
    let mut changes: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    for edit in raw {
        let uri = workspace.address(&edit.path);
        let key = (uri.clone(), format!("{:?}", edit.range));
        if !seen.insert(key) {
            continue;
        }
        let range = reply::range(edit.range);
        changes
            .entry(uri)
            .or_default()
            .push(json!({ "range": range, "newText": edit.text }));
    }
    json!({ "changes": changes })
}

/// Why a declaration cannot be renamed, if it cannot.
pub(crate) fn refused(
    compilation: &Compilation,
    target: &RenameTarget,
    library: &Library,
    host: &impl Host,
) -> Option<String> {
    if library.module_of(target.file).is_some() {
        return Some("names in the standard library cannot be renamed".to_owned());
    }
    let path = Path::new(compilation.files[target.file].path());
    if host.is_git_file(path) {
        return Some("names in a package from Git cannot be renamed".to_owned());
    }
    None
}

/// The message of a rename that was refused.
pub(crate) fn problem(problem: &RenameProblem) -> String {
    match problem {
        RenameProblem::NoName => "there is no name to rename here".to_owned(),
        RenameProblem::Unsupported => "this name cannot be renamed".to_owned(),
        RenameProblem::InvalidName(_) => "this is not a valid name here".to_owned(),
        RenameProblem::Taken(name) => format!("`{name}` already exists here"),
        RenameProblem::Hidden(name) => format!("`{name}` would be hidden here"),
    }
}
