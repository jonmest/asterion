//! What `textDocument/completion` answers. The text in the editor is read to find out what is
//! asked: what can follow a dot, the variants in a pattern after `match`, or the names in scope
//! and the keywords that can start a statement. The latest analysis answers if it knows the code
//! before the place, and the one before it otherwise. Neither has to be of the text in the editor:
//! a place in the text that did not change since is the same place in theirs, so the editor does
//! not wait for its last change to be analyzed.

use asterion_compile::asterion_syntax::ast::{self, AstNode};
use asterion_compile::asterion_syntax::{SyntaxKind, SyntaxToken, parse};
use asterion_compile::{Candidate, CandidateKind, Library};
use asterion_span::TextSize;
use serde_json::{Value, json};

use crate::hints::Imports;
use crate::reply;
use crate::text::{self, Encoding, Position};
use crate::typing::derived::{self, Setting};
use crate::workspace::Analyzed;

/// The keywords that start a statement in code.
const IN_CODE: [&str; 10] = [
    "let", "if", "match", "for", "while", "return", "break", "continue", "defer", "handle",
];

/// The keywords that start a declaration.
const AT_TOP: [&str; 11] = [
    "fn", "pub", "type", "opaque", "effect", "trait", "impl", "import", "test", "let", "extern",
];

/// What is asked at a place.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// The place is in a comment or in text, or a new name is written there.
    Nothing,
    /// What follows a dot after the code that ends at the first offset, up to the end of the name
    /// at the second.
    Member(usize, usize),
    /// The name of a field after a dot with nothing before it, as `.title`, which starts at the first
    /// offset. In a path such as `.pool.size`, the name before the last dot ends at the second.
    NamedField(usize, Option<usize>),
    /// A pattern in `match value {`, where `value` ends at this offset.
    Variant(usize),
    /// A name that starts at this offset, and whether a keyword can be there.
    Name(usize, Keywords),
    /// A trait in the `deriving` of a type, whose name starts at this offset.
    Derived(usize),
    /// A module path after `import` with the prefix already written.
    ImportPaths(String),
    /// The names in the parentheses of an import of this path.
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
    /// What was typed of the name at the place.
    word: String,
    /// What a trait after `deriving` can have to know there.
    settings: Vec<&'static Setting>,
}

impl Question {
    pub(crate) fn new(source: &str, position: Position, encoding: Encoding) -> Self {
        let offset = usize::from(text::offset(source, position, encoding));
        let before = source.get(..offset).unwrap_or_default();
        Self {
            asked: asked(source, offset),
            word: last_word(before).to_owned(),
            settings: derived::settings_at(source, offset),
        }
    }

    /// Names that the file does not import yet, if a name is asked for. They are those of the
    /// letters that were typed, so the editor has to ask again after the next one.
    pub(crate) fn importable(
        &self,
        analyses: &[Analyzed<'_>],
        library: &Library,
    ) -> Vec<Candidate> {
        let is_derived = matches!(self.asked, Asked::Derived(_));
        let is_name = matches!(
            self.asked,
            Asked::Name(_, Keywords::None | Keywords::InCode)
        );
        let Some(analyzed) = analyses.first().filter(|_| is_name || is_derived) else {
            return Vec::new();
        };
        let library = analyzed.library(library);
        let compilation = analyzed.compilation;
        let mut found = compilation.importable(library, analyzed.file, &self.word);
        if is_derived {
            found.retain(|other| other.kind == CandidateKind::Trait);
        }
        found
    }

    /// What can follow a dot after a name that nothing in the file has, but another module.
    pub(crate) fn importable_members(
        &self,
        analyses: &[Analyzed<'_>],
        library: &Library,
        source: &str,
    ) -> Option<Vec<Candidate>> {
        let (Asked::Member(end, _), Some(analyzed)) = (&self.asked, analyses.first()) else {
            return None;
        };
        let before = source.get(..*end)?;
        let name = last_word(before);
        let ahead = before.strip_suffix(name)?;
        let library = analyzed.library(library);
        let compilation = analyzed.compilation;
        let is_alone = !name.is_empty() && !ahead.ends_with('.');
        is_alone.then(|| compilation.importable_members(library, analyzed.file, name))?
    }

    /// The candidates of the first analysis that knows what is asked, or `None` if none does.
    pub(crate) fn candidates(
        &self,
        analyses: &[Analyzed<'_>],
        library: &Library,
        source: &str,
    ) -> Option<Vec<Candidate>> {
        analyses.iter().find_map(|analyzed| {
            let library = analyzed.library(library);
            let compilation = analyzed.compilation;
            let file = analyzed.file;
            let at = |offset| place_in(compilation.files[file].text(), source, offset);
            match &self.asked {
                Asked::Nothing => Some(Vec::new()),
                Asked::Member(end, _) => {
                    at(*end).and_then(|end| compilation.members(library, file, end))
                }
                Asked::NamedField(start, inside) => {
                    let inside = inside.map(|end| at(end).ok_or(())).transpose().ok()?;
                    let start = at(*start)?;
                    compilation.named_fields(library, file, start, inside)
                }
                Asked::Variant(end) => {
                    at(*end).and_then(|end| compilation.variants(library, file, end))
                }
                Asked::Name(start, _) => {
                    at(*start).map(|start| compilation.names(library, file, start))
                }
                Asked::Derived(start) => {
                    at(*start).map(|start| compilation.derivable(library, file, start))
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

    /// The answer, with the candidates that were found, the keywords that can be there, and the
    /// names to import, in this order. `source` is the text that gets the imports.
    pub(crate) fn answer(
        &self,
        candidates: &[Candidate],
        importable: &[Candidate],
        source: &str,
        encoding: Encoding,
    ) -> Value {
        let imports = Imports::new(source);
        let written = |candidate| item(candidate, &imports, source, encoding);
        let mut items: Vec<_> = candidates.iter().map(written).collect();
        let is_name = matches!(self.asked, Asked::Name(..) | Asked::Derived(_));
        if let Asked::Name(_, keywords) = self.asked {
            let words = match keywords {
                Keywords::None => &[][..],
                Keywords::InCode => &IN_CODE[..],
                Keywords::AtTop => &AT_TOP[..],
            };
            items.extend(words.iter().map(|word| keyword(word)));
        }
        items.extend(self.settings.iter().map(|setting| derived::item(setting)));
        // A variable hides a module, so what the module has cannot be written there.
        let is_hidden = |other: &&Candidate| {
            let name = other.written.as_ref().unwrap_or(&other.label);
            let first = name.split('.').next().unwrap_or_default();
            let mut known = candidates.iter();
            known.any(|known| known.label == first && known.kind != CandidateKind::Module)
        };
        let importable = importable.iter().filter(|other| !is_hidden(other));
        items.extend(importable.map(written));
        for (number, item) in items.iter_mut().enumerate() {
            if let Some(fields) = item.as_object_mut() {
                fields.insert("sortText".to_owned(), json!(format!("{number:04}")));
            }
        }
        json!({ "isIncomplete": is_name, "items": items })
    }
}

/// The letters before the place that are one name.
fn last_word(before: &str) -> &str {
    let mut words = before.rsplit(|character: char| !is_name(character));
    words.next().unwrap_or_default()
}

/// Whether the place is in a comment, in text, or in a name that the code gives to something new,
/// where no other name helps.
fn needs_no_name(source: &str, offset: usize, word: &str) -> bool {
    let root = parse(source).syntax();
    let Ok(at) = TextSize::try_from(offset) else {
        return true;
    };
    let tokens = root.token_at_offset(at);
    let is_quote =
        |token: &SyntaxToken| matches!(token.kind(), SyntaxKind::Quote | SyntaxKind::RawQuote);
    let is_empty_text = tokens.clone().count() == 2 && tokens.clone().all(|token| is_quote(&token));
    let is_inside = tokens.left_biased().is_some_and(|token| {
        let kind = token.kind();
        let is_open = matches!(
            kind,
            SyntaxKind::LineComment | SyntaxKind::DocComment | SyntaxKind::StringText
        );
        let is_before_end = kind == SyntaxKind::BlockComment && at < token.text_range().end();
        token.text_range().start() < at && (is_open || is_before_end)
    });
    if is_empty_text || is_inside {
        return true;
    }
    let ahead = source.get(..offset - word.len()).unwrap_or_default();
    let declaring = last_word(ahead.trim_end_matches(' '));
    let is_lower = !word.starts_with(|first: char| first.is_uppercase());
    is_lower && ahead.ends_with(' ') && matches!(declaring, "let" | "mut" | "fn")
}

/// What is asked at `offset` of `source`.
fn asked(source: &str, offset: usize) -> Asked {
    let before = source.get(..offset).unwrap_or_default();
    let word = last_word(before);
    if needs_no_name(source, offset, word) {
        return Asked::Nothing;
    }
    let start = before.len() - word.len();
    let ahead = before.get(..start).unwrap_or_default();
    if let Some(found) = import_asked(before) {
        return found;
    }
    if let Some(found) = named_field(source, start) {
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
    if derived::is_derived(source, offset) {
        return Asked::Derived(start);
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

/// What an import asks, if `before` ends in one. Its names can be on lines of their own.
fn import_asked(before: &str) -> Option<Asked> {
    let open = before.rsplit_once('(');
    let open = open.filter(|(_, names)| !names.contains(')'));
    let first = open.map_or(before, |(first, _)| first);
    let start = first.rfind('\n').map_or(0, |end| end + 1);
    let line = before.get(start..).unwrap_or_default().trim_start();
    // An import that passes on names asks for the same (MOD-33).
    let line = ["pub(pkg) ", "pub "]
        .into_iter()
        .find_map(|word| line.strip_prefix(word))
        .unwrap_or(line);
    let rest = line.strip_prefix("import ")?;
    if let Some((path, names)) = rest.split_once('(') {
        let path = path.trim();
        return Some(if path.is_empty() || names.contains(')') {
            Asked::Nothing
        } else {
            Asked::ImportNames(path.to_owned())
        });
    }
    let path = rest.trim_start();
    path.contains('/')
        .then(|| Asked::ImportPaths(path.to_owned()))
}

/// What is asked if the dot before `start` belongs to the name of a field, as `.title` (EXP-67).
fn named_field(source: &str, start: usize) -> Option<Asked> {
    let dot = TextSize::try_from(start.checked_sub(1)?).ok()?;
    let token = parse(source).syntax().token_at_offset(dot).right_biased()?;
    let named = token.parent()?;
    if token.kind() != SyntaxKind::Dot || named.kind() != SyntaxKind::NamedFieldExpr {
        return None;
    }
    let is_first = named.text_range().start() == dot;
    let start = usize::from(named.text_range().start());
    Some(Asked::NamedField(
        start,
        (!is_first).then(|| usize::from(dot)),
    ))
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
    // While the record after `..` is typed, no field is asked about.
    let update = ast::UpdateExpr::cast(node)?;
    let base = update.base()?.value()?.syntax().text_range().end();
    (base < at).then(|| usize::from(base))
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

/// A candidate as the protocol writes it, with the change of the imports that it needs.
fn item(candidate: &Candidate, imports: &Imports<'_>, source: &str, encoding: Encoding) -> Value {
    let label = candidate.written.as_ref().unwrap_or(&candidate.label);
    let mut item = json!({
        "label": label,
        "kind": kind(candidate.kind),
        "detail": candidate.detail,
    });
    let Some(fields) = item.as_object_mut() else {
        return item;
    };
    let mut add = |name: &str, value: Value| fields.insert(name.to_owned(), value);
    if !candidate.doc.is_empty() {
        let doc = json!({ "kind": "markdown", "value": candidate.doc });
        add("documentation", doc);
    }
    if candidate.written.is_some() {
        // `req` finds `http.request`.
        add("filterText", json!(candidate.label));
        add("insertText", json!(label));
    }
    if let Some(import) = &candidate.import {
        let mut imports = imports.clone();
        imports.add(&import.path, import.name.as_deref());
        let changes = imports.changes().into_iter().map(|change| {
            let range = reply::range(text::range(source, change.range, encoding));
            json!({ "range": range, "newText": change.text })
        });
        add("additionalTextEdits", changes.collect());
        add("labelDetails", json!({ "description": import.path }));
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
