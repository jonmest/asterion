//! The answers to the requests about a document: what is at a place, where it is declared, the
//! outline, and the formatted text.

use asterion_compile::{Outline, OutlineKind, Spot};
use asterion_span::TextSize;
use serde_json::{Value, json};

use crate::reply;
use crate::text::{self, Encoding, Position, Range};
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

/// What `textDocument/definition` answers: where the name at the place is declared. Names of the
/// standard library have no place: its files are inside the compiler.
pub(crate) fn definition(
    workspace: &Workspace,
    analyzed: &Analyzed<'_>,
    position: Position,
    encoding: Encoding,
) -> Value {
    let found = spot(analyzed, position, encoding);
    let place = found.and_then(|(spot, _)| spot.referred.as_ref()?.place);
    let Some(place) = place else {
        return Value::Null;
    };
    let file = &analyzed.compilation.files[place.file];
    let range = text::range(file.text(), place.range, encoding);
    json!({ "uri": workspace.address(file.path()), "range": reply::range(range) })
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
fn kind(kind: OutlineKind) -> u32 {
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
