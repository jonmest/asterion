//! The answers to the requests about a document: what is at a place, where it is declared, the
//! outline, and the formatted text.

use asterion_compile::{Library, Outline, OutlineKind, Referred, Spot};
use asterion_span::{SourceFile, Span, TextRange, TextSize};
use serde_json::{Value, json};

use crate::diagnostics;
use crate::hints;
use crate::host::{self, Host, Role};
use crate::reply;
use crate::text::{self, Encoding, Position, Range};
use crate::typing::{derived, outward};
use crate::uri;
use crate::workspace::{Analyzed, Around, Workspace};

/// What `textDocument/hover` shows: the type of the code at the place, and the declaration that
/// it refers to with its doc comment.
pub(crate) fn hover(
    analyzed: &Analyzed<'_>,
    offset: TextSize,
    around: &Around<'_, impl Host>,
) -> Value {
    let compilation = analyzed.compilation;
    let source = compilation.files[analyzed.file].text();
    if let Some((range, meaning)) = derived::meaning_at(source, offset) {
        return hovered(meaning, text::range(source, range, around.encoding));
    }
    let spot = compilation.index.at(analyzed.file, offset);
    let own = own_name(analyzed, offset, analyzed.library(around.library), spot);
    let (range, shown, referred) = match (own, spot) {
        (Some((range, referred)), _) => (range, None, Some(referred)),
        (None, Some(spot)) => (spot.range, shown(spot), spot.referred.clone()),
        (None, None) => return Value::Null,
    };
    let mut parts = Vec::new();
    if let Some(shown) = &shown {
        parts.push(code(shown));
    }
    if let Some(referred) = &referred {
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
    if outward::is_at(source, offset) {
        parts.push(outward::MEANING.to_owned());
    }
    let range = text::range(source, range, around.encoding);
    hovered(&parts.join("\n\n---\n\n"), range)
}

fn hovered(shown: &str, range: Range) -> Value {
    json!({
        "contents": { "kind": "markdown", "value": shown },
        "range": reply::range(range),
    })
}

/// The name of a variable with its type, or the type of other code.
fn shown(spot: &Spot) -> Option<String> {
    match (&spot.name, &spot.ty) {
        (Some(name), Some(ty)) => Some(format!("{name}: {ty}")),
        (Some(name), None) => Some(name.clone()),
        (None, ty) => ty.clone(),
    }
}

/// The declaration that the name at a place stands for, if the innermost code around it is about
/// something else: `Board` in `Board.save()`, where the whole is the operation, or an operation in
/// a clause of `handle`.
fn own_name(
    analyzed: &Analyzed<'_>,
    offset: TextSize,
    library: &Library,
    spot: Option<&Spot>,
) -> Option<(TextRange, Referred)> {
    let compilation = analyzed.compilation;
    let (range, referred) = compilation.referred(library, analyzed.file, offset)?;
    let written = |file: &SourceFile, range: TextRange| {
        let text = file
            .text()
            .get(usize::from(range.start())..usize::from(range.end()));
        text.unwrap_or_default().to_owned()
    };
    let name = written(&compilation.files[analyzed.file], range);
    let place = spot.and_then(|spot| spot.referred.as_ref()?.place);
    // What `deriving` wrote is at the name of the trait, which itself stands for something else.
    let is_derived = |place: Span| place.file == analyzed.file && place.range == range;
    let is_same = place.is_some_and(|place| {
        Some(place) == referred.place
            || !is_derived(place) && written(&compilation.files[place.file], place.range) == name
    });
    (!is_same).then_some((range, referred))
}

/// What `textDocument/definition` answers: where the name at the place is declared. A declaration
/// of the standard library is in the file that the host wrote for it.
pub(crate) fn definition(
    workspace: &Workspace,
    analyzed: &Analyzed<'_>,
    offset: TextSize,
    around: &Around<'_, impl Host>,
) -> Value {
    let compilation = analyzed.compilation;
    let spot = compilation.index.at(analyzed.file, offset);
    let own = own_name(analyzed, offset, analyzed.library(around.library), spot);
    let place = match own {
        Some((_, referred)) => referred.place,
        None => spot.and_then(|spot| spot.referred.as_ref()?.place),
    };
    let Some(place) = place else {
        return Value::Null;
    };
    let file = &compilation.files[place.file];
    let uri = match compilation.library_module(place.file) {
        Some(module) => match &workspace.library {
            Some(folder) => uri::from_path(&host::library_file(folder, module)),
            None => return Value::Null,
        },
        None => workspace.address(file.path()),
    };
    let range = text::range(file, place.range, around.encoding);
    json!({ "uri": uri, "range": reply::range(range) })
}

/// What `textDocument/documentSymbol` answers: the declarations of the file as a tree.
pub(crate) fn symbols(analyzed: &Analyzed<'_>, encoding: Encoding) -> Value {
    let source = &analyzed.compilation.files[analyzed.file];
    let outline = analyzed.compilation.index.outline(analyzed.file);
    Value::Array(
        outline
            .iter()
            .map(|item| symbol(item, source, encoding))
            .collect(),
    )
}

fn symbol(item: &Outline, source: &SourceFile, encoding: Encoding) -> Value {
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
    place: &hints::Place<'_>,
) -> Value {
    if analyzed.role() == Role::LibraryCopy {
        return json!([]);
    }
    let source = &analyzed.compilation.files[analyzed.file];
    let mut actions = hints::reported_actions(analyzed.compilation, analyzed.file, place);
    // While there are errors, the hints about panics are not shown.
    let is_program = analyzed.role() == Role::Program;
    if is_program && !diagnostics::has_error(analyzed.compilation, analyzed.file) {
        let hints = hints::actions(
            analyzed.compilation,
            library,
            analyzed.file,
            source.text(),
            place,
        );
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

/// Code in a block of Markdown.
fn code(text: &str) -> String {
    format!("```asterion\n{text}\n```")
}
