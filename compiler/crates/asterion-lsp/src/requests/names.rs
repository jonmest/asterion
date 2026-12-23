//! Every use of a name, in the whole workspace or in one file.

use asterion_span::TextSize;
use serde_json::{Value, json};

use crate::decode::Declarations;
use crate::host::{self, Host};
use crate::renaming::uses::{self, Place};
use crate::reply;
use crate::text;
use crate::uri;
use crate::workspace::{Analyzed, Around, Workspace};

/// The answer to `textDocument/references`.
pub(crate) fn references(
    workspace: &Workspace,
    analyzed: &Analyzed<'_>,
    offset: TextSize,
    declarations: Declarations,
    around: &mut Around<'_, impl Host>,
) -> Value {
    let Some(target) = uses::target(analyzed, offset, around) else {
        return json!([]);
    };
    let is_wanted =
        |place: &&Place| declarations == Declarations::Included || !place.is_declaration;
    let programs = target.programs(workspace, around);
    let places = uses::of(&programs, &target, around);
    let mut found: Vec<_> = places
        .iter()
        .filter(is_wanted)
        .map(|place| location(workspace, place))
        .collect();
    // The files of the standard library are not searched, but its declaration is shown.
    let file = target.declared.place.file;
    if declarations == Declarations::Included
        && let (Some(module), Some(folder)) = (
            analyzed.compilation.library_module(file),
            &workspace.library,
        )
    {
        let source = analyzed.compilation.files[file].text();
        let range = text::range(source, target.declared.place.range, around.encoding);
        let uri = uri::from_path(&host::library_file(folder, module));
        found.push(json!({ "uri": uri, "range": reply::range(range) }));
    }
    Value::Array(found)
}

/// The answer to `textDocument/implementation`: the clauses that handle an operation, and the
/// implementations of a trait or of one of its functions.
pub(crate) fn implementations(
    workspace: &Workspace,
    analyzed: &Analyzed<'_>,
    offset: TextSize,
    around: &mut Around<'_, impl Host>,
) -> Value {
    let Some(target) = uses::target(analyzed, offset, around) else {
        return json!([]);
    };
    let programs = target.programs(workspace, around);
    let places = uses::of(&programs, &target, around);
    let found = places.iter().filter(|place| place.found.is_implementation);
    Value::Array(found.map(|place| location(workspace, place)).collect())
}

/// The answer to `textDocument/documentHighlight`.
pub(crate) fn highlight(
    analyzed: &Analyzed<'_>,
    offset: TextSize,
    around: &Around<'_, impl Host>,
) -> Value {
    let (compilation, file) = (analyzed.compilation, analyzed.file);
    let library = analyzed.library(around.library);
    let Some(declared) = compilation.declared(library, file, offset) else {
        return json!([]);
    };
    let source = compilation.files[file].text();
    let found = compilation.uses_in(library, file).into_iter();
    let found = found.filter(|found| found.place == declared.place);
    let highlighted = found.map(|found| {
        let range = text::range(source, found.range, around.encoding);
        json!({ "range": reply::range(range), "kind": 1 })
    });
    Value::Array(highlighted.collect())
}

fn location(workspace: &Workspace, place: &Place) -> Value {
    json!({ "uri": workspace.address(&place.path), "range": reply::range(place.range) })
}
