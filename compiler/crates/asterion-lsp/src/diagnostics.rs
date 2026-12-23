//! The errors and warnings of a compilation, as the editor shows them.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use asterion_compile::{Compilation, Library};
use asterion_diag::{Diagnostic, Location, Report, Severity};
use asterion_span::{FileId, Span, UnorderedSet};
use serde_json::{Value, json};

use crate::hints;
use crate::reply;
use crate::text::{self, Encoding};

/// Finds the address of a file of the analyzed package, or `None` for another file.
pub(crate) type UriOf<'workspace> = dyn Fn(&str) -> Option<String> + 'workspace;

/// How a compilation is shown: which files get diagnostics, and in which encoding.
pub(crate) struct Shown<'workspace> {
    pub(crate) uri_of: &'workspace UriOf<'workspace>,
    pub(crate) encoding: Encoding,
    /// Whether places where a program can stop get a hint.
    pub(crate) has_hints: bool,
}

/// The diagnostics of each file of the package, by its address.
pub(crate) fn of(
    compilation: &Compilation,
    library: &Library,
    shown: &Shown<'_>,
) -> BTreeMap<String, Vec<Value>> {
    let mut files: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut broken: UnorderedSet<FileId> = UnorderedSet::default();
    for diagnostic in &compilation.diagnostics {
        let Some(span) = place(compilation, diagnostic.report().location()) else {
            continue;
        };
        if is_error(diagnostic.severity()) {
            broken.insert(span.file);
        }
        let file = &compilation.files[span.file];
        let Some(uri) = (shown.uri_of)(file.path()) else {
            continue;
        };
        let converted = convert(compilation, diagnostic, span, shown);
        files.entry(uri).or_default().push(converted);
    }
    let files_with_hints = compilation.files.iter().filter(|_| shown.has_hints);
    for (file, source) in files_with_hints {
        let Some(uri) = (shown.uri_of)(source.path()) else {
            continue;
        };
        if broken.contains(&file) {
            continue;
        }
        let found = hints::of(compilation, library, file, shown.encoding);
        if !found.is_empty() {
            files.entry(uri).or_default().extend(found);
        }
    }
    files
}

fn is_error(severity: Severity) -> bool {
    matches!(severity, Severity::Error | Severity::InternalError)
}

/// Whether the file has an error that keeps its hints from being shown.
pub(crate) fn has_error(compilation: &Compilation, file: FileId) -> bool {
    compilation.diagnostics.iter().any(|diagnostic| {
        is_error(diagnostic.severity())
            && place(compilation, diagnostic.report().location())
                .is_some_and(|span| span.file == file)
    })
}

/// One diagnostic that the analysis could not make, such as one about `asterion.toml`, at the
/// start of the file.
pub(crate) fn at_start(message: &str) -> Value {
    let start = text::Position {
        line: 0,
        character: 0,
    };
    json!({
        "range": reply::range(text::Range { start, end: start }),
        "severity": 1,
        "source": "asterion",
        "message": message,
    })
}

pub(crate) fn place(compilation: &Compilation, location: Location) -> Option<Span> {
    match location {
        Location::Text(span) => Some(span),
        Location::Node(anchor) => compilation.find(anchor),
    }
}

fn convert(
    compilation: &Compilation,
    diagnostic: &Diagnostic,
    span: Span,
    shown: &Shown<'_>,
) -> Value {
    let report = diagnostic.report();
    let source = compilation.files[span.file].text();
    let range = text::range(source, span.range, shown.encoding);
    let severity = match diagnostic.severity() {
        Severity::Error | Severity::InternalError => 1,
        Severity::Warning => 2,
    };
    let mut message = message(report);
    let mut related = Vec::new();
    for label in report.labels() {
        let Some(place) = place(compilation, label.location) else {
            continue;
        };
        let file = &compilation.files[place.file];
        if let Some(uri) = (shown.uri_of)(file.path()) {
            let range = text::range(file.text(), place.range, shown.encoding);
            let location = json!({ "uri": uri, "range": reply::range(range) });
            related.push(json!({ "location": location, "message": label.message }));
        } else {
            // A place in another package, or in the standard library, which has no file.
            let line = file.line_column(place.range.start()).line;
            write!(message, "\n{}:{line}: {}", file.path(), label.message).ok();
        }
    }
    let mut converted = json!({
        "range": reply::range(range),
        "severity": severity,
        "source": "asterion",
        "message": message,
    });
    if let Some(fields) = converted.as_object_mut() {
        if let Some(rule) = report.rule() {
            fields.insert("code".to_owned(), json!(rule.id()));
        }
        if !related.is_empty() {
            fields.insert("relatedInformation".to_owned(), json!(related));
        }
    }
    converted
}

/// The text of a report: its message, what is needed and what there is under each other, its
/// notes, and its hints. Editors show it in a font whose letters can have different widths, so
/// the marks under the parts that differ, which `asterion build` shows, are left out: they would
/// stand in the wrong places.
pub(crate) fn message(report: &Report) -> String {
    let mut lines = vec![report.message().to_owned()];
    if let Some(difference) = report.compared() {
        let name = match &difference.expected_name {
            Some(name) => format!(" (`{name}`)"),
            None => String::new(),
        };
        let expected = format!("expected{name}:");
        let width = expected.len().max("actual:".len()) + 1;
        lines.push(format!("{expected:<width$}{}", difference.expected));
        lines.push(format!("{:<width$}{}", "actual:", difference.actual));
    }
    lines.extend(report.notes().iter().cloned());
    let hints = report.hints().iter();
    lines.extend(hints.map(|hint| format!("help: {}", hint.message)));
    lines.join("\n")
}
