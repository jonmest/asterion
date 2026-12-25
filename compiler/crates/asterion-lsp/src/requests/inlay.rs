//! The types and effects that the compiler inferred but the code does not write.

use asterion_compile::InlayKind;
use serde_json::{Value, json};

use crate::reply;
use crate::text::{self, Encoding, Range};
use crate::workspace::Analyzed;

/// The answer to `textDocument/inlayHint`.
pub(crate) fn answer(analyzed: &Analyzed<'_>, range: Option<Range>, encoding: Encoding) -> Value {
    let source = &analyzed.compilation.files[analyzed.file];
    let range = range.map(|range| text::text_range(source.text(), range, encoding));
    let hints = analyzed
        .compilation
        .index
        .inlays(analyzed.file)
        .iter()
        .filter(|inlay| range.is_none_or(|range| range.contains_inclusive(inlay.offset)))
        .map(|inlay| {
            let position = reply::position(text::position(source, inlay.offset, encoding));
            let mut value = json!({ "position": position, "label": inlay.label, "kind": 1 });
            if inlay.kind == InlayKind::Effects
                && let Some(fields) = value.as_object_mut()
            {
                fields.insert("paddingLeft".to_owned(), json!(true));
            }
            value
        });
    Value::Array(hints.collect())
}
