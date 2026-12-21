//! Every use of a name, across the project or in one file.

use asterion_compile::Compilation;
use asterion_span::{FileId, Span, TextRange};
use serde_json::{Value, json};

use crate::decode::Declarations;
use crate::host;
use crate::reply;
use crate::text::{self, Encoding, Position};
use crate::uri;
use crate::workspace::{Analyzed, Workspace};

/// The answer to `textDocument/references`.
pub(crate) fn references(
    workspace: &Workspace,
    analyzed: &Analyzed<'_>,
    position: Position,
    encoding: Encoding,
    declarations: Declarations,
) -> Value {
    let Some(target) = target(analyzed, position, encoding) else {
        return json!([]);
    };
    let compilation = analyzed.compilation;
    let mut found: Vec<(FileId, TextRange)> = Vec::new();
    for (file, _) in compilation.files.iter() {
        for spot in compilation.index.spots(file) {
            let Some(referred) = &spot.referred else {
                continue;
            };
            if referred.place != Some(target) {
                continue;
            }
            let is_declaration = file == target.file && spot.range == target.range;
            if is_declaration && declarations == Declarations::Excluded {
                continue;
            }
            found.push((file, spot.range));
        }
    }
    found.sort_by(|left, right| {
        let left_source = &compilation.files[left.0];
        let right_source = &compilation.files[right.0];
        left_source
            .path()
            .cmp(right_source.path())
            .then(left.1.start().cmp(&right.1.start()))
            .then(left.1.end().cmp(&right.1.end()))
    });
    found.dedup_by(|left, right| left.0 == right.0 && left.1 == right.1);
    if declarations == Declarations::Included
        && !found
            .iter()
            .any(|(file, range)| *file == target.file && *range == target.range)
    {
        found.push((target.file, target.range));
    }
    let locations = found
        .into_iter()
        .map(|(file, range)| location(workspace, compilation, file, range, encoding));
    Value::Array(locations.collect())
}

/// The answer to `textDocument/documentHighlight`.
pub(crate) fn highlight(analyzed: &Analyzed<'_>, position: Position, encoding: Encoding) -> Value {
    let Some(target) = target(analyzed, position, encoding) else {
        return json!([]);
    };
    let source = analyzed.compilation.files[analyzed.file].text();
    let mut found: Vec<TextRange> = analyzed
        .compilation
        .index
        .spots(analyzed.file)
        .iter()
        .filter(|spot| spot.referred.as_ref().and_then(|referred| referred.place) == Some(target))
        .map(|spot| spot.range)
        .collect();
    found.sort_by_key(|range| (range.start(), range.end()));
    found.dedup();
    let highlighted = found.into_iter().map(|range| {
        let range = reply::range(text::range(source, range, encoding));
        json!({ "range": range, "kind": 1 })
    });
    Value::Array(highlighted.collect())
}

/// Where the declaration of the name at `position` is written.
fn target(analyzed: &Analyzed<'_>, position: Position, encoding: Encoding) -> Option<Span> {
    let source = analyzed.compilation.files[analyzed.file].text();
    let offset = text::offset(source, position, encoding);
    let spot = analyzed.compilation.index.at(analyzed.file, offset)?;
    spot.referred.as_ref()?.place
}

/// Where `range` of `file` is, as a `Location`.
fn location(
    workspace: &Workspace,
    compilation: &Compilation,
    file: FileId,
    range: TextRange,
    encoding: Encoding,
) -> Value {
    let source = &compilation.files[file];
    let uri = match (compilation.is_library(file), workspace.library.as_ref()) {
        (true, Some(folder)) => {
            let module = compilation.module_of(file).unwrap_or_default();
            uri::from_path(&host::library_file(folder, module))
        }
        (true, None) | (false, _) => workspace.address(source.path()),
    };
    let range = reply::range(text::range(source.text(), range, encoding));
    json!({ "uri": uri, "range": range })
}
