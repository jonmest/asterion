//! Every use of a name, across the project or in one file.

use asterion_compile::Compilation;
use asterion_span::{FileId, Span, TextRange};
use serde_json::{Value, json};

use crate::decode::Declarations;
use crate::reply;
use crate::text::{self, Encoding, Position};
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
    let locations = found
        .into_iter()
        .map(|(file, range)| location(workspace, compilation, file, range, encoding));
    Value::Array(locations.collect())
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
    let uri = workspace.address(source.path());
    let range = reply::range(text::range(source.text(), range, encoding));
    json!({ "uri": uri, "range": range })
}
