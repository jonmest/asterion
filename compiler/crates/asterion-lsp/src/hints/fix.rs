//! Turns hints into quick fixes that the editor offers.

use asterion_compile::{Compilation, Library};
use asterion_span::{FileId, TextRange};
use serde_json::{Map, Value, json};

use crate::hints::record::{Fix, Hint, Operand, Wrap};
use crate::hints::{walk, warned};
use crate::reply;
use crate::text::{self, Encoding};

/// Where the editor asked for actions, and which file it is showing.
pub(crate) struct Place<'ask> {
    /// The address of the document.
    pub(crate) uri: &'ask str,
    /// The address of another file of the program, by its path.
    pub(crate) address_of: &'ask dyn Fn(&str) -> String,
    /// The selected range, in bytes.
    pub(crate) range: TextRange,
    /// How positions are counted in the answer.
    pub(crate) encoding: Encoding,
}

/// The quick fixes for the hints that `place` touches.
pub(crate) fn actions(
    compilation: &Compilation,
    library: &Library,
    file: FileId,
    source: &str,
    place: &Place<'_>,
) -> Vec<Value> {
    let hints = walk::list(compilation, library, file);
    // Where a warning about a value from outside replaces the hint, its fix is offered anywhere on
    // the warning (TYP-65).
    let warned = warned::of(compilation, file);
    let offered = |hint: &&Hint| warned::covering(&warned, hint.range).unwrap_or(hint.range);
    let touched = hints
        .iter()
        .filter(|hint| touches(offered(hint), place.range));
    touched
        .filter_map(|hint| action(source, hint, place))
        .collect()
}

/// Whether the selected range touches the place of a hint.
pub(super) fn touches(hint: TextRange, range: TextRange) -> bool {
    range.start() <= hint.end() && hint.start() <= range.end()
}

/// One quick fix action, if the hint has a safe edit.
fn action(source: &str, hint: &Hint, place: &Place<'_>) -> Option<Value> {
    let fix = hint.fix.as_ref()?;
    let (range, new_text, name) = edit(source, fix)?;
    let edit = json!({
        "range": reply::range(text::range(source, range, place.encoding)),
        "newText": new_text,
    });
    let mut changes = Map::new();
    changes.insert(place.uri.to_owned(), json!([edit]));
    let title = format!("Use `{name}`, which gives `None`");
    Some(json!({
        "title": title,
        "kind": "quickfix",
        "edit": { "changes": Value::Object(changes) },
    }))
}

/// The range to replace, its new text, and the name of the safe function.
fn edit(source: &str, fix: &Fix) -> Option<(TextRange, String, &'static str)> {
    match fix {
        Fix::Binary {
            range,
            name,
            left,
            right,
        } => {
            let left = operand(source, left)?;
            let right = operand(source, right)?;
            let text = format!("{left}.{name}({right})");
            Some((*range, text, *name))
        }
        Fix::Index {
            range,
            array,
            position,
        } => {
            let array = operand(source, array)?;
            let position = slice(source, *position)?;
            let text = format!("{array}.get({position})");
            Some((*range, text, "get"))
        }
        Fix::Rename { range, name } => Some((*range, (*name).to_owned(), *name)),
    }
}

/// An operand as it is written, with parentheses if the fix needs them.
fn operand(source: &str, operand: &Operand) -> Option<String> {
    let text = slice(source, operand.range)?;
    match operand.wrap {
        Wrap::AsIs => Some(text.to_owned()),
        Wrap::Parentheses => Some(format!("({text})")),
    }
}

fn slice(source: &str, range: TextRange) -> Option<&str> {
    source.get(usize::from(range.start())..usize::from(range.end()))
}
