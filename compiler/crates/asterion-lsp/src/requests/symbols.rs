//! The public names of every file in the project, for `workspace/symbol`.

use asterion_compile::asterion_syntax::ast::{AstNode, Item, SourceFile};
use asterion_compile::asterion_syntax::parse;
use asterion_compile::asterion_syntax::{SyntaxElement, SyntaxKind};
use asterion_compile::{Library, OutlineKind};
use asterion_span::TextRange;
use serde_json::{Value, json};

use crate::answers;
use crate::reply;
use crate::text::{self, Encoding, Range};
use crate::workspace::Workspace;

/// A public declaration that matches the query.
struct FoundSymbol {
    name: String,
    kind: OutlineKind,
    uri: String,
    range: Range,
}

/// What finds the symbols of every file.
struct Collector<'workspace, 'query> {
    workspace: &'workspace Workspace,
    needle: &'query str,
    encoding: Encoding,
    found: Vec<FoundSymbol>,
}

/// The answer to `workspace/symbol`.
pub(crate) fn answer(
    workspace: &Workspace,
    library: &Library,
    query: &str,
    encoding: Encoding,
) -> Value {
    let needle = query.to_lowercase();
    let mut collector = Collector {
        workspace,
        needle: &needle,
        encoding,
        found: Vec::new(),
    };
    for compilation in workspace.projects() {
        for (file, source) in compilation.files.iter() {
            if library.module_of(file).is_some() {
                continue;
            }
            collector.add_file(source.path(), source.text());
        }
    }
    let mut found = collector.found;
    found.sort_by(|left, right| {
        left.uri
            .cmp(&right.uri)
            .then(left.range.start.line.cmp(&right.range.start.line))
            .then(left.range.start.character.cmp(&right.range.start.character))
            .then(left.range.end.line.cmp(&right.range.end.line))
            .then(left.range.end.character.cmp(&right.range.end.character))
            .then(left.name.cmp(&right.name))
    });
    found.dedup_by(|left, right| {
        left.uri == right.uri
            && left.range == right.range
            && left.name == right.name
            && left.kind == right.kind
    });
    let symbols = found.iter().map(symbol_json);
    Value::Array(symbols.collect())
}

impl Collector<'_, '_> {
    /// Adds the matching public declarations of one file.
    fn add_file(&mut self, path: &str, source: &str) {
        let parsed = parse(source);
        let Some(syntax) = SourceFile::cast(parsed.syntax()) else {
            return;
        };
        let uri = self.workspace.address(path);
        for item in syntax.items() {
            if !is_public(&item) {
                continue;
            }
            let Some((name, kind)) = symbol_of(&item) else {
                continue;
            };
            if !name.to_lowercase().contains(self.needle) {
                continue;
            }
            let range = text::range(source, trimmed(&item), self.encoding);
            self.found.push(FoundSymbol {
                name,
                kind,
                uri: uri.clone(),
                range,
            });
        }
    }
}

/// Whether the declaration is written with `pub` and not `pub(pkg)`.
fn is_public(item: &Item) -> bool {
    let Some(visibility) = item.visibility() else {
        return false;
    };
    !visibility
        .syntax()
        .children_with_tokens()
        .any(|part| part.kind() == SyntaxKind::LParen)
}

/// The name and kind of a declaration that has a name.
fn symbol_of(item: &Item) -> Option<(String, OutlineKind)> {
    let (kind, token) = match item {
        Item::Fn(function) => (OutlineKind::Function, function.name()?),
        Item::TypeDecl(declared) => (OutlineKind::Type, declared.name()?),
        Item::Trait(declared) => (OutlineKind::Trait, declared.name()?),
        Item::Effect(declared) => (OutlineKind::Effect, declared.name()?),
        Item::Const(declared) => (OutlineKind::Value, declared.name()?),
        Item::Impl(_) | Item::Extern(_) | Item::Test(_) => return None,
    };
    Some((token.text().to_owned(), kind))
}

/// The range of the declaration without comments and spaces around it.
fn trimmed(item: &Item) -> TextRange {
    let mut tokens = item
        .syntax()
        .descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .filter(|token| !token.kind().is_trivia());
    let first = tokens
        .next()
        .map_or(item.syntax().text_range().start(), |token| {
            token.text_range().start()
        });
    let end = tokens
        .last()
        .map_or(item.syntax().text_range().end(), |token| {
            token.text_range().end()
        });
    TextRange::new(first, end)
}

/// A found symbol as the protocol writes it.
fn symbol_json(symbol: &FoundSymbol) -> Value {
    let range = reply::range(symbol.range);
    json!({
        "name": symbol.name,
        "kind": answers::kind(symbol.kind),
        "location": { "uri": symbol.uri, "range": range },
    })
}
