//! What `textDocument/completion` answers. The text in the editor is read to find out what is
//! asked: what can follow a dot, the variants in a pattern after `match`, or the names in scope
//! and the keywords that can start a statement. The latest analysis answers if it knows the code
//! before the place, and the one before it otherwise. Neither has to be of the text in the editor:
//! a place in the text that did not change since is the same place in theirs, so the editor does
//! not wait for its last change to be analyzed.

use asterion_compile::asterion_syntax::ast::{self, AstNode};
use asterion_compile::asterion_syntax::{SyntaxKind, parse};
use asterion_compile::{Candidate, CandidateKind, Library};
use asterion_span::TextSize;
use serde_json::{Value, json};

use crate::text::{self, Encoding, Position};
use crate::workspace::Analyzed;

/// The keywords that start a statement in code.
const IN_CODE: [&str; 11] = [
    "let", "if", "match", "for", "while", "return", "break", "continue", "defer", "handle", "try",
];

/// The keywords that start a declaration.
const AT_TOP: [&str; 11] = [
    "fn", "pub", "type", "opaque", "effect", "trait", "impl", "import", "test", "let", "extern",
];

/// What is asked at a place.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// What follows a dot after the code that ends at the first offset, up to the end of the name
    /// at the second.
    Member(usize, usize),
    /// A pattern in `match value {`, where `value` ends at this offset.
    Variant(usize),
    /// A name that starts at this offset, and whether a keyword can be there.
    Name(usize, Keywords),
    /// A module path after `import` with the prefix already written.
    ImportPaths(String),
    /// The names after `import path with`.
    ImportNames(String),
    /// The fields of the record whose constructor or base ends at this offset.
    Fields(usize),
}

/// Which keywords can be at a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keywords {
    None,
    InCode,
    AtTop,
}

/// What is asked at a place in a document.
pub(crate) struct Question {
    asked: Asked,
}

impl Question {
    pub(crate) fn new(source: &str, position: Position, encoding: Encoding) -> Self {
        let offset = usize::from(text::offset(source, position, encoding));
        Self {
            asked: asked(source, offset),
        }
    }

    /// The candidates of the first analysis that knows what is asked, or `None` if none does.
    pub(crate) fn candidates(
        &self,
        analyses: &[Analyzed<'_>],
        library: &Library,
        source: &str,
    ) -> Option<Vec<Candidate>> {
        analyses.iter().find_map(|analyzed| {
            let compilation = analyzed.compilation;
            let file = analyzed.file;
            let at = |offset| place_in(compilation.files[file].text(), source, offset);
            match &self.asked {
                Asked::Member(end, _) => {
                    at(*end).and_then(|end| compilation.members(library, file, end))
                }
                Asked::Variant(end) => {
                    at(*end).and_then(|end| compilation.variants(library, file, end))
                }
                Asked::Name(start, _) => {
                    at(*start).map(|start| compilation.names(library, file, start))
                }
                Asked::ImportPaths(prefix) => {
                    Some(compilation.import_paths(library, file, prefix.as_str()))
                }
                Asked::ImportNames(path) => {
                    Some(compilation.import_names(library, file, path.as_str()))
                }
                Asked::Fields(end) => {
                    at(*end).and_then(|end| compilation.record_fields(library, file, end))
                }
            }
        })
    }

    /// The text without the dot and the name after it, in which the code before the dot is
    /// complete, if a dot is asked about.
    pub(crate) fn without_member(&self, source: &str) -> Option<String> {
        let Asked::Member(end, word_end) = &self.asked else {
            return None;
        };
        Some(format!(
            "{}{}",
            source.get(..*end)?,
            source.get(*word_end..)?
        ))
    }

    /// The answer, with the candidates that were found and the keywords that can be there, in
    /// this order.
    pub(crate) fn answer(&self, candidates: &[Candidate]) -> Value {
        let mut items: Vec<_> = candidates.iter().map(item).collect();
        if let Asked::Name(_, keywords) = self.asked {
            let words = match keywords {
                Keywords::None => &[][..],
                Keywords::InCode => &IN_CODE[..],
                Keywords::AtTop => &AT_TOP[..],
            };
            items.extend(words.iter().map(|word| keyword(word)));
        }
        for (number, item) in items.iter_mut().enumerate() {
            if let Some(fields) = item.as_object_mut() {
                fields.insert("sortText".to_owned(), json!(format!("{number:04}")));
            }
        }
        json!({ "isIncomplete": false, "items": items })
    }
}

/// What is asked at `offset` of `source`.
fn asked(source: &str, offset: usize) -> Asked {
    let before = source.get(..offset).unwrap_or_default();
    let word = before
        .rsplit(|character: char| !is_name(character))
        .next()
        .unwrap_or_default();
    let start = before.len() - word.len();
    let ahead = before.get(..start).unwrap_or_default();
    if let Some(found) = import_asked(before) {
        return found;
    }
    if let Some(end) = record_end(source, offset) {
        return Asked::Fields(end);
    }
    if let Some(dot) = ahead.strip_suffix('.')
        && !dot.ends_with('.')
        && dot.ends_with(|character: char| is_name(character) || ")]}\"'".contains(character))
    {
        let rest = source.get(offset..).unwrap_or_default();
        let word_end = offset + rest.len() - rest.trim_start_matches(is_name).len();
        return Asked::Member(dot.len(), word_end);
    }
    let line = ahead.rsplit('\n').next().unwrap_or_default();
    let starts_line = line.trim().is_empty();
    let opening = innermost_brace(ahead);
    if starts_line || line.trim_end().ends_with('|') {
        let scrutinee = opening.and_then(|brace| scrutinee(ahead, brace));
        if let Some(end) = scrutinee {
            return Asked::Variant(end);
        }
    }
    let keywords = match (starts_line, opening) {
        (false, _) => Keywords::None,
        (true, Some(_)) => Keywords::InCode,
        (true, None) => Keywords::AtTop,
    };
    Asked::Name(start, keywords)
}

/// What an import asks, if the line before `before` is an import.
fn import_asked(before: &str) -> Option<Asked> {
    let line = before.rsplit('\n').next().unwrap_or_default();
    let line = line.trim_start();
    let rest = line.strip_prefix("import ")?;
    if let Some((path, after)) = rest.split_once(" with ") {
        let _ = after;
        let path = path.trim();
        if path.is_empty() {
            return None;
        }
        return Some(Asked::ImportNames(path.to_owned()));
    }
    let path = rest.trim_start();
    path.contains('/')
        .then(|| Asked::ImportPaths(path.to_owned()))
}

/// Where the constructor or base of the record around `offset` ends.
fn record_end(source: &str, offset: usize) -> Option<usize> {
    if offset == 0 {
        return None;
    }
    let parsed = parse(source);
    let at = TextSize::try_from(offset).ok()?;
    let node = parsed
        .syntax()
        .descendants()
        .filter(|node| {
            matches!(node.kind(), SyntaxKind::RecordExpr | SyntaxKind::UpdateExpr)
                && node.text_range().start() < at
                && at <= node.text_range().end()
        })
        .min_by_key(|node| node.text_range().len())?;
    if let Some(record) = ast::RecordExpr::cast(node.clone()) {
        return record
            .name()
            .map(|name| usize::from(name.syntax().text_range().end()));
    }
    let update = ast::UpdateExpr::cast(node)?;
    update
        .base()
        .map(|base| usize::from(base.syntax().text_range().end()))
}

pub(crate) fn is_name(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// The offset of the innermost `{` in `text` that is not closed in it.
fn innermost_brace(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    for (offset, character) in text.char_indices().rev() {
        match character {
            '}' => depth += 1,
            '{' if depth == 0 => return Some(offset),
            '{' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Where the value after `match` ends, if the brace at `brace` opens the arms of a `match`.
fn scrutinee(text: &str, brace: usize) -> Option<usize> {
    let before = text.get(..brace)?.trim_end();
    let line = before.rsplit('\n').next()?;
    let at = line.rfind("match ")?;
    let is_word = line.get(..at).is_none_or(|start| !start.ends_with(is_name));
    let value = line.get(at + "match ".len()..)?.trim();
    (is_word && !value.is_empty()).then_some(before.len())
}

/// The place in `analyzed` that is the place `offset` in `source`, if the texts are the same from
/// the start of its line up to it: the same if the texts are the same up to it, or shifted if they
/// are the same from the start of its line on.
pub(crate) fn place_in(analyzed: &str, source: &str, offset: usize) -> Option<TextSize> {
    let same_start = analyzed
        .bytes()
        .zip(source.bytes())
        .take_while(|(old, new)| old == new)
        .count();
    let longest_end = analyzed.len().min(source.len()) - same_start;
    let same_end = analyzed
        .bytes()
        .rev()
        .zip(source.bytes().rev())
        .take(longest_end)
        .take_while(|(old, new)| old == new)
        .count();
    let line_start = source
        .get(..offset)
        .and_then(|before| before.rfind('\n'))
        .map_or(0, |newline| newline + 1);
    let place = if offset <= same_start {
        offset
    } else if line_start >= source.len() - same_end {
        offset + analyzed.len() - source.len()
    } else {
        return None;
    };
    TextSize::try_from(place).ok()
}

/// A candidate as the protocol writes it.
fn item(candidate: &Candidate) -> Value {
    let mut item = json!({
        "label": candidate.label,
        "kind": kind(candidate.kind),
        "detail": candidate.detail,
    });
    if !candidate.doc.is_empty()
        && let Some(fields) = item.as_object_mut()
    {
        let doc = json!({ "kind": "markdown", "value": candidate.doc });
        fields.insert("documentation".to_owned(), doc);
    }
    item
}

fn keyword(word: &str) -> Value {
    // 14 is the kind of a keyword.
    json!({ "label": word, "kind": 14 })
}

/// The number of the protocol for a kind of candidate.
fn kind(kind: CandidateKind) -> u32 {
    match kind {
        CandidateKind::Variable => 6,
        CandidateKind::Function => 3,
        CandidateKind::Field => 5,
        CandidateKind::Variant => 20,
        CandidateKind::Operation => 2,
        CandidateKind::Type => 22,
        CandidateKind::Trait | CandidateKind::Effect => 8,
        CandidateKind::Value => 21,
        CandidateKind::Module => 9,
    }
}

#[cfg(test)]
mod tests {
    use super::{AT_TOP, Asked, IN_CODE, Keywords, asked, place_in};

    fn at_bar(text: &str) -> Asked {
        let offset = text.find('|').unwrap();
        asked(&text.replace('|', ""), offset)
    }

    #[test]
    fn the_text_says_what_is_asked() {
        assert_eq!(at_bar("  model.ti|tle"), Asked::Member(7, 13));
        assert_eq!(at_bar("  f(x).|"), Asked::Member(6, 7));
        assert_eq!(at_bar("  0..|"), Asked::Name(5, Keywords::None));
        assert_eq!(at_bar("fn f() {\n  l|"), Asked::Name(11, Keywords::InCode));
        assert_eq!(at_bar("f|"), Asked::Name(0, Keywords::AtTop));
        let pattern = "fn f(s: Shape) {\n  match s {\n    Circle(r) => r\n    |";
        assert_eq!(at_bar(pattern), Asked::Variant(26));
        let body = "fn f(s: Shape) {\n  match s {\n    Circle(r) => |";
        assert!(matches!(at_bar(body), Asked::Name(_, Keywords::None)));
    }

    #[test]
    fn places_are_found_in_an_older_text() {
        let old = "let a = b\nlet c = d\n";
        let new = "let a = b.\nlet c = d\n";
        assert_eq!(place_in(old, new, 9).map(u32::from), Some(9));
        assert_eq!(place_in(old, new, 19).map(u32::from), Some(18));
        assert_eq!(place_in(old, new, 10), None);
        // `b` is not the code before the dot in the new text.
        assert_eq!(place_in("  items.\n", "  n.\n", 3), None);
    }

    #[test]
    fn keywords_are_words_of_the_language() {
        for word in IN_CODE.iter().chain(&AT_TOP) {
            assert!(asterion_compile::is_word(word), "{word}");
        }
    }
}
