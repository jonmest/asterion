//! Diagnostics as JSON, one object each.

use asterion_diag::{Diagnostic, Edge, Edit, Location, Part, Severity, Side};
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
            let edits = edits_to_json(&hint.edits, sources);
            json!({ "message": hint.message, "edits": edits })
        })
        .collect();
    let fixes: Vec<_> = (report.fixes().iter())
        .map(|fix| {
            let edits = edits_to_json(&fix.edits, sources);
            json!({ "title": fix.title, "edits": edits })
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
        "fixes": fixes,
        "difference": difference,
    })
}

/// The changes of a hint or a fix. Each has the place where it happens and what is new there.
fn edits_to_json(edits: &[Edit], sources: &Sources<'_>) -> Vec<Value> {
    let place = |location: &Location| location_to_json(*location, sources);
    let edits = edits.iter().map(|edit| match edit {
        Edit::Replace {
            location,
            replacement,
        } => json!({ "location": place(location), "replacement": replacement }),
        Edit::Import { file, path, name } => {
            let file = sources.files[*file].path();
            json!({ "path": file, "import": path, "name": name })
        }
        Edit::DropImported(location) => json!({ "drop_imported": place(location) }),
        Edit::Insert {
            location,
            side: Edge::Before,
            text,
        } => json!({ "location": place(location), "before": text }),
        Edit::Insert {
            location,
            side: Edge::After,
            text,
        }
        | Edit::Follow { location, text } => {
            json!({ "location": place(location), "after": text })
        }
        Edit::Derive { location, name } => json!({ "location": place(location), "derive": name }),
        Edit::Bounds { location, names } => {
            json!({ "location": place(location), "bounds": names })
        }
        Edit::Rename { location, from, to } => {
            json!({ "location": place(location), "rename": from, "to": to })
        }
        Edit::RenameField { location, from, to } => {
            json!({ "location": place(location), "rename_field": from, "to": to })
        }
        Edit::Effects { function, effects } => {
            json!({ "location": place(function), "effects": effects })
        }
        Edit::Answer { location, can_fail } => {
            json!({ "location": place(location), "answer": { "can_fail": can_fail } })
        }
        Edit::Arms { location, arms } => json!({ "location": place(location), "arms": arms }),
        Edit::Fields { location, fields } => {
            json!({ "location": place(location), "fields": fields })
        }
    });
    edits.collect()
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
