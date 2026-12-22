//! Quick fixes for errors and warnings whose message says what to write (PKG-24).

use asterion_compile::Compilation;
use asterion_diag::{Edit, Location};
use asterion_span::{FileId, Span, TextRange};
use serde_json::{Map, Value, json};

use crate::hints::fix::{self, Place};
use crate::hints::imports::Imports;
use crate::reply;
use crate::text;

/// A part of the text, and what takes its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) range: TextRange,
    pub(crate) text: String,
}

/// The quick fixes for the errors and warnings of `file` that `place` touches. Each hint of a
/// message is one, if it says what to change.
pub(crate) fn actions(compilation: &Compilation, file: FileId, place: &Place<'_>) -> Vec<Value> {
    let source = compilation.files[file].text();
    let mut found = Vec::new();
    for diagnostic in &compilation.diagnostics {
        let report = diagnostic.report();
        let is_here = |span: Span| span.file == file && fix::touches(span.range, place.range);
        if !span(compilation, report.location()).is_some_and(is_here) {
            continue;
        }
        for hint in report.hints() {
            if let Some(changes) = changes(compilation, file, &hint.edits) {
                found.push(action(source, &hint.message, &changes, place));
            }
        }
    }
    found
}

fn span(compilation: &Compilation, location: Location) -> Option<Span> {
    match location {
        Location::Text(span) => Some(span),
        Location::Node(anchor) => compilation.find(anchor),
    }
}

/// The changes of the text that `edits` stand for. `None` if there are none, or if one is about
/// something that is not in `file`.
fn changes(compilation: &Compilation, file: FileId, edits: &[Edit]) -> Option<Vec<Change>> {
    let source = compilation.files[file].text();
    let range_of = |location| {
        let span = span(compilation, location)?;
        (span.file == file).then_some(span.range)
    };
    let mut imports = Imports::new(source);
    let mut changes = Vec::new();
    for edit in edits {
        match edit {
            Edit::Replace {
                location,
                replacement,
            } => changes.push(Change {
                range: range_of(*location)?,
                text: replacement.clone(),
            }),
            Edit::Import {
                file: into,
                path,
                name,
            } if *into == file => imports.add(path, name.as_deref()),
            Edit::Import { .. } => return None,
            Edit::DropImported(location) => imports.drop(range_of(*location)?),
        }
    }
    changes.extend(imports.changes());
    (!changes.is_empty()).then_some(changes)
}

fn action(source: &str, title: &str, changes: &[Change], place: &Place<'_>) -> Value {
    let edits = changes.iter().map(|change| {
        json!({
            "range": reply::range(text::range(source, change.range, place.encoding)),
            "newText": change.text,
        })
    });
    let mut files = Map::new();
    files.insert(place.uri.to_owned(), edits.collect());
    json!({
        "title": title,
        "kind": "quickfix",
        "edit": { "changes": Value::Object(files) },
    })
}
