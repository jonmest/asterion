//! The answers to the requests about a document: what is at a place, where it is declared, the
//! outline, and the formatted text.

use asterion_compile::{Library, Outline, OutlineKind, Spot};
use asterion_span::{TextRange, TextSize};
use serde_json::{Value, json};

use crate::diagnostics;
use crate::hints;
use crate::host;
use crate::reply;
use crate::text::{self, Encoding, Position, Range};
use crate::uri;
use crate::workspace::{Analyzed, Workspace};

/// What `textDocument/hover` shows: the type of the code at the place, and the declaration that
/// it refers to with its doc comment.
pub(crate) fn hover(analyzed: &Analyzed<'_>, position: Position, encoding: Encoding) -> Value {
    let Some((spot, source)) = spot(analyzed, position, encoding) else {
        return Value::Null;
    };
    let shown = match (&spot.name, &spot.ty) {
        (Some(name), Some(ty)) => Some(format!("{name}: {ty}")),
        (Some(name), None) => Some(name.clone()),
        (None, Some(ty)) => Some(ty.clone()),
        (None, None) => None,
    };
    let mut parts = Vec::new();
    if let Some(shown) = &shown {
        parts.push(code(shown));
    }
    if let Some(referred) = &spot.referred {
        if !referred.header.is_empty() && shown.as_ref() != Some(&referred.header) {
            parts.push(code(&referred.header));
        }
        if !referred.doc.is_empty() {
            parts.push(referred.doc.clone());
        }
    }
    if parts.is_empty() {
        return Value::Null;
    }
    let range = text::range(source, spot.range, encoding);
    json!({
        "contents": { "kind": "markdown", "value": parts.join("\n\n---\n\n") },
        "range": reply::range(range),
    })
}

/// A place in an analyzed document.
pub(crate) struct Asked<'analysis> {
    pub(crate) analyzed: &'analysis Analyzed<'analysis>,
    pub(crate) position: Position,
    pub(crate) encoding: Encoding,
}

/// What `textDocument/definition` answers: where the name at the place is declared. A declaration
/// of the standard library is in the file that the host wrote for it.
pub(crate) fn definition(workspace: &Workspace, library: &Library, asked: &Asked<'_>) -> Value {
    let analyzed = asked.analyzed;
    let found = spot(analyzed, asked.position, asked.encoding);
    let place = found.and_then(|(spot, _)| spot.referred.as_ref()?.place);
    let Some(place) = place else {
        return Value::Null;
    };
    let file = &analyzed.compilation.files[place.file];
    let uri = match library.module_of(place.file) {
        Some(module) => match &workspace.library {
            Some(folder) => uri::from_path(&host::library_file(folder, module)),
            None => return Value::Null,
        },
        None => workspace.address(file.path()),
    };
    let range = text::range(file.text(), place.range, asked.encoding);
    json!({ "uri": uri, "range": reply::range(range) })
}

/// What `textDocument/documentSymbol` answers: the declarations of the file as a tree.
pub(crate) fn symbols(analyzed: &Analyzed<'_>, encoding: Encoding) -> Value {
    let source = analyzed.compilation.files[analyzed.file].text();
    let outline = analyzed.compilation.index.outline(analyzed.file);
    Value::Array(
        outline
            .iter()
            .map(|item| symbol(item, source, encoding))
            .collect(),
    )
}

fn symbol(item: &Outline, source: &str, encoding: Encoding) -> Value {
    let children: Vec<_> = item
        .children
        .iter()
        .map(|child| symbol(child, source, encoding))
        .collect();
    let name = if item.name.is_empty() {
        "?"
    } else {
        &item.name
    };
    json!({
        "name": name,
        "kind": kind(item.kind),
        "range": reply::range(text::range(source, item.range, encoding)),
        "selectionRange": reply::range(text::range(source, item.name_range, encoding)),
        "children": children,
    })
}

/// The number of the protocol for a kind of declaration.
pub(crate) fn kind(kind: OutlineKind) -> u32 {
    match kind {
        OutlineKind::Function | OutlineKind::Test => 12,
        OutlineKind::Operation => 6,
        OutlineKind::Field => 8,
        OutlineKind::Trait | OutlineKind::Effect => 11,
        OutlineKind::Implementation => 19,
        OutlineKind::Value => 14,
        OutlineKind::Variant => 22,
        OutlineKind::Type => 23,
    }
}

/// What `textDocument/codeAction` answers: quick fixes for the errors, warnings, and
/// hints that the range touches.
pub(crate) fn code_actions(
    analyzed: &Analyzed<'_>,
    library: &Library,
    range: TextRange,
    uri: &str,
    encoding: Encoding,
) -> Value {
    let source = analyzed.compilation.files[analyzed.file].text();
    let place = hints::Place {
        uri,
        range,
        encoding,
    };
    let mut actions = hints::reported_actions(analyzed.compilation, analyzed.file, &place);
    // While there are errors, the hints about panics are not shown.
    if !diagnostics::has_error(analyzed.compilation, analyzed.file) {
        let hints = hints::actions(analyzed.compilation, library, analyzed.file, source, &place);
        actions.extend(hints);
    }
    json!(actions)
}

/// The result of `textDocument/formatting`: one change that replaces the whole text, none if it is
/// formatted, or `None` if it cannot be formatted, as when it does not parse.
pub(crate) fn formatting(source: &str, encoding: Encoding) -> Option<Value> {
    let formatted = asterion_fmt::format(source).ok()?;
    if formatted == source {
        return Some(json!([]));
    }
    let end = text::position(source, TextSize::try_from(source.len()).ok()?, encoding);
    let start = Position {
        line: 0,
        character: 0,
    };
    let whole = reply::range(Range { start, end });
    Some(json!([{ "range": whole, "newText": formatted }]))
}

/// The innermost spot at a place, and the text of its file.
fn spot<'analysis>(
    analyzed: &Analyzed<'analysis>,
    position: Position,
    encoding: Encoding,
) -> Option<(&'analysis Spot, &'analysis str)> {
    let source = analyzed.compilation.files[analyzed.file].text();
    let offset = text::offset(source, position, encoding);
    let spot = analyzed.compilation.index.at(analyzed.file, offset)?;
    Some((spot, source))
}

/// Code in a block of Markdown.
fn code(text: &str) -> String {
    format!("```asterion\n{text}\n```")
}
