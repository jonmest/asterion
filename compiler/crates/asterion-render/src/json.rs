//! Diagnostics as JSON, one object each.

use asterion_diag::{Diagnostic, Location, Severity};
use asterion_spec::SpecRule;
use serde_json::{Value, json};

use crate::Sources;

/// Describes a diagnostic with positions that are already looked up.
pub fn to_json(diagnostic: &Diagnostic, sources: &Sources<'_>) -> Value {
    let report = diagnostic.report();
    let place = |location| location_to_json(location, sources);
    let labels: Vec<_> = (report.labels().iter())
        .map(|label| json!({ "location": place(label.location), "message": label.message }))
        .collect();
    let hints: Vec<_> = (report.hints().iter())
        .map(|hint| {
            let edits: Vec<_> = (hint.edits.iter())
                .map(|edit| json!({ "location": place(edit.location), "replacement": edit.replacement }))
                .collect();
            json!({ "message": hint.message, "edits": edits })
        })
        .collect();
    json!({
        "severity": match diagnostic.severity() {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::InternalError => "internal-error",
        },
        "rule": report.rule().map(SpecRule::id),
        "message": report.message(),
        "location": place(report.location()),
        "labels": labels,
        "notes": report.notes(),
        "hints": hints,
    })
}

/// Byte offsets for programs, and line and column for people. `null` if the node is gone.
fn location_to_json(location: Location, sources: &Sources<'_>) -> Value {
    let Some(span) = sources.span(location) else {
        return Value::Null;
    };
    let file = &sources.files[span.file];
    let start = file.line_column(span.range.start());
    json!({
        "path": file.path(),
        "start": u32::from(span.range.start()),
        "end": u32::from(span.range.end()),
        "line": start.line,
        "column": start.column,
    })
}
