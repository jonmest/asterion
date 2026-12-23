//! What `textDocument/signatureHelp` answers: the function of the call around a place, its
//! parameters, and the one that the place is in. The text in the editor says which call it is,
//! and the candidates of completion say what the function is: those after the dot of
//! `value.name(`, or the names in scope for `name(`.

use asterion_compile::{Candidate, CandidateKind, Library};
use asterion_span::TextSize;
use serde_json::{Value, json};

use crate::text::{self, Encoding, Position};
use crate::typing::completion;
use crate::workspace::Analyzed;

/// The call around a place.
pub(crate) struct Call {
    callee: Callee,
    /// How many arguments come before the place.
    before: usize,
}

/// How the function of a call is named.
enum Callee {
    /// `name(`, where the name starts at the offset.
    Named(usize, String),
    /// `code.name(`, where the code before the dot ends at the offset.
    Member(usize, String),
}

/// A function that is called, and how many arguments come before those in the parentheses.
pub(crate) struct Called {
    candidate: Candidate,
    /// 1 for a value before the dot, which is the first argument (EXP-39).
    given: usize,
}

impl Call {
    /// The innermost call whose parentheses are open at the place.
    pub(crate) fn find(source: &str, position: Position, encoding: Encoding) -> Option<Self> {
        let offset = usize::from(text::offset(source, position, encoding));
        let before = source.get(..offset)?;
        let (open, commas) = open_parenthesis(before)?;
        let ahead = before.get(..open)?;
        let name = ahead
            .rsplit(|character: char| !completion::is_name(character))
            .next()?;
        let start = open.checked_sub(name.len())?;
        if name.is_empty() {
            return None;
        }
        let rest = ahead.get(..start)?;
        let callee = match rest.strip_suffix('.') {
            Some(dot) if !dot.ends_with('.') => Callee::Member(dot.len(), name.to_owned()),
            Some(_) | None => Callee::Named(start, name.to_owned()),
        };
        Some(Self {
            callee,
            before: commas,
        })
    }

    /// The function that is called, found by the first analysis that knows it.
    pub(crate) fn called(
        &self,
        analyses: &[Analyzed<'_>],
        library: &Library,
        source: &str,
    ) -> Option<Called> {
        analyses.iter().find_map(|analyzed| {
            let library = analyzed.library(library);
            let compilation = analyzed.compilation;
            let file = analyzed.file;
            let at = |offset| completion::place_in(compilation.files[file].text(), source, offset);
            let (candidates, name, given) = match &self.callee {
                Callee::Named(start, name) => {
                    (compilation.names(library, file, at(*start)?), name, 0)
                }
                Callee::Member(end, name) => {
                    let end = at(*end)?;
                    let given = usize::from(is_value_before(analyzed, library, end));
                    (compilation.members(library, file, end)?, name, given)
                }
            };
            let mut callable = candidates.into_iter().filter(|candidate| {
                matches!(
                    candidate.kind,
                    CandidateKind::Function | CandidateKind::Operation | CandidateKind::Variant
                )
            });
            let candidate = callable.find(|candidate| candidate.label == *name)?;
            Some(Called { candidate, given })
        })
    }

    /// The answer for the function that is called.
    pub(crate) fn answer(&self, called: &Called) -> Value {
        let header = &called.candidate.detail;
        let parameters: Vec<_> = parameters(header)
            .into_iter()
            .map(|parameter| json!({ "label": parameter }))
            .collect();
        let mut signature = json!({ "label": header, "parameters": parameters });
        if !called.candidate.doc.is_empty()
            && let Some(fields) = signature.as_object_mut()
        {
            let doc = json!({ "kind": "markdown", "value": called.candidate.doc });
            fields.insert("documentation".to_owned(), doc);
        }
        json!({
            "signatures": [signature],
            "activeSignature": 0,
            "activeParameter": self.before + called.given,
        })
    }
}

/// Whether the code before the dot that ends at `end` is a value, not a module, a type, or an
/// effect, whose functions take no value before the dot.
fn is_value_before(analyzed: &Analyzed<'_>, library: &Library, end: TextSize) -> bool {
    let text = analyzed.compilation.files[analyzed.file].text();
    let before = text.get(..usize::from(end)).unwrap_or_default();
    let word = before
        .rsplit(|character: char| !completion::is_name(character))
        .next();
    let word = word.unwrap_or_default();
    if word.starts_with(char::is_uppercase) {
        return false;
    }
    let names = analyzed.compilation.names(library, analyzed.file, end);
    !names
        .iter()
        .any(|name| name.kind == CandidateKind::Module && name.label == word)
}

/// The innermost `(` in `text` that is not closed in it, and how many commas are between it and
/// the end, outside of other brackets. `None` if another bracket is open first.
fn open_parenthesis(text: &str) -> Option<(usize, usize)> {
    let mut depth = 0_usize;
    let mut commas = 0;
    for (offset, character) in text.char_indices().rev() {
        match character {
            ')' | ']' | '}' => depth += 1,
            '(' if depth == 0 => return Some((offset, commas)),
            '[' | '{' if depth == 0 => return None,
            '(' | '[' | '{' => depth -= 1,
            ',' if depth == 0 => commas += 1,
            _ => {}
        }
    }
    None
}

/// The parameters in a header such as `pub fn map[T, U](list: List[T], change: fn(T) -> U)`, as
/// they are written.
fn parameters(header: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut depth = 0_usize;
    let mut current: Option<String> = None;
    for character in header.chars() {
        let Some(parameter) = current.as_mut() else {
            match character {
                '[' => depth += 1,
                ']' => depth = depth.saturating_sub(1),
                '(' if depth == 0 => current = Some(String::new()),
                _ => {}
            }
            continue;
        };
        match character {
            '(' | '[' | '{' => depth += 1,
            ')' if depth == 0 => break,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                found.push(parameter.trim().to_owned());
                parameter.clear();
                continue;
            }
            _ => {}
        }
        parameter.push(character);
    }
    found.extend(current.map(|last| last.trim().to_owned()));
    found.retain(|parameter| !parameter.is_empty());
    found
}

#[cfg(test)]
mod tests {
    use super::{open_parenthesis, parameters};

    #[test]
    fn parameters_are_read_from_the_header() {
        assert_eq!(
            parameters("pub fn map[T, U](list: List[T], change: fn(T) -> U) -> List[U]"),
            ["list: List[T]", "change: fn(T) -> U"]
        );
        assert_eq!(parameters("Circle(f64)"), ["f64"]);
        assert!(parameters("fn read_all() -> String").is_empty());
        assert!(parameters("Square { side: f64 }").is_empty());
    }

    #[test]
    fn the_open_call_is_found() {
        assert_eq!(open_parenthesis("f(a, g(b, c), "), Some((1, 2)));
        assert_eq!(open_parenthesis("f([1, 2"), None);
        assert_eq!(open_parenthesis("f(x) "), None);
    }
}
