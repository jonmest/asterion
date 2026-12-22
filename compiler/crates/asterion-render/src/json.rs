//! Diagnostics as JSON, one object each.

use asterion_diag::{Diagnostic, Edit, Location, Part, Severity, Side};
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
                .map(|edit| match edit {
                    Edit::Replace {
                        location,
                        replacement,
                    } => {
                        json!({ "location": place(*location), "replacement": replacement })
                    }
                    Edit::Import { file, path, name } => {
                        let file = sources.files[*file].path();
                        json!({ "path": file, "import": path, "name": name })
                    }
                    Edit::DropImported(location) => json!({ "drop_imported": place(*location) }),
                })
                .collect();
            json!({ "message": hint.message, "edits": edits })
        })
        .collect();
    let difference = report.compared().map(|difference| {
        json!({
            "expected": difference.expected,
            "actual": difference.actual,
            "expected_name": difference.expected_name,
            "parts": part_to_json(&difference.parts),
        })
    });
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
        "difference": difference,
    })
}

/// The parts of a difference, as `{"same": text}`, `{"changed": [expected, actual]}`,
/// `{"fits": [expected, actual]}`, `{"expected": text}` or `{"actual": text}` for text that only
/// one side has, a list of parts, or `{"open": text, "items": [...], "close": text}`, where an
/// item that only one side has is `{"expected": part}` or `{"actual": part}`.
fn part_to_json(part: &Part) -> Value {
    match part {
        Part::Same(text) => json!({ "same": text }),
        Part::Changed { expected, actual } => json!({ "changed": [expected, actual] }),
        Part::Fits { expected, actual } => json!({ "fits": [expected, actual] }),
        Part::Only(Side::Expected, text) => json!({ "expected": text }),
        Part::Only(Side::Actual, text) => json!({ "actual": text }),
        Part::Sequence(parts) => Value::Array(parts.iter().map(part_to_json).collect()),
        Part::List(list) => {
            let items: Vec<_> = (list.items.iter())
                .map(|item| match item.only {
                    Some(Side::Expected) => json!({ "expected": part_to_json(&item.part) }),
                    Some(Side::Actual) => json!({ "actual": part_to_json(&item.part) }),
                    None => part_to_json(&item.part),
                })
                .collect();
            json!({ "open": list.open, "items": items, "close": list.close })
        }
    }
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
