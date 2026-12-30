//! The names of every file in the workspace, for `workspace/symbol`.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::PathBuf;

use asterion_compile::OutlineKind;
use asterion_compile::asterion_syntax::ast::{AstNode, Item, SourceFile};
use asterion_compile::asterion_syntax::parse;
use asterion_compile::asterion_syntax::{SyntaxElement, SyntaxKind};
use asterion_span::TextRange;
use serde_json::{Value, json};

use crate::answers;
use crate::host::{Host, Role};
use crate::reply;
use crate::text::{self, Encoding, Range};
use crate::workspace::{Around, Workspace};

/// Who can use a declaration, from few to many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Visible {
    Module,
    Package,
    Everywhere,
}

/// A declaration that matches the query.
struct FoundSymbol {
    name: String,
    kind: OutlineKind,
    visible: Visible,
    /// The module that has it.
    module: String,
    uri: String,
    range: Range,
}

/// A file of the workspace.
struct Searched {
    module: String,
    text: String,
}

/// The answer to `workspace/symbol`: the declarations whose name contains `query`, those that most
/// code can use first.
pub(crate) fn answer(
    workspace: &Workspace,
    query: &str,
    around: &mut Around<'_, impl Host>,
) -> Value {
    let needle = query.to_lowercase();
    let mut found = Vec::new();
    for (path, file) in files(workspace, around) {
        let uri = workspace.address(&path);
        add_file(&uri, &file, &needle, around.encoding, &mut found);
    }
    // Those of one file stay in the order of the text.
    found.sort_by_key(|symbol| Reverse(symbol.visible));
    Value::Array(found.iter().map(symbol_json).collect())
}

/// The files of all packages of the workspaces that have an open document, and of what these
/// packages use, by their path.
fn files(workspace: &Workspace, around: &mut Around<'_, impl Host>) -> BTreeMap<String, Searched> {
    let mut packages: Vec<PathBuf> = workspace.open_paths().cloned().collect();
    let others: Vec<_> = packages
        .iter()
        .flat_map(|path| around.host.workspace_files(path))
        .collect();
    packages.extend(others);
    let mut files = BTreeMap::new();
    for path in packages {
        if files.contains_key(&*path.to_string_lossy()) {
            continue;
        }
        let Ok(loaded) = around.host.packages(&path) else {
            continue;
        };
        // The names of the library that a program uses are not those of the workspace.
        if loaded.role == Role::LibraryCopy {
            continue;
        }
        let packages = loaded.packages.into_iter();
        let sources = packages.flat_map(|package| package.sources);
        for source in sources {
            let open = workspace.text_at(source.path.as_ref()).map(str::to_owned);
            let text = open.unwrap_or(source.text);
            let module = source.module;
            files
                .entry(source.path)
                .or_insert(Searched { module, text });
        }
    }
    files
}

/// Adds the matching declarations of one file.
fn add_file(
    uri: &str,
    file: &Searched,
    needle: &str,
    encoding: Encoding,
    found: &mut Vec<FoundSymbol>,
) {
    if !file.text.to_lowercase().contains(needle) {
        return;
    }
    let Some(syntax) = SourceFile::cast(parse(&file.text).syntax()) else {
        return;
    };
    for item in syntax.items() {
        let Some((name, kind)) = symbol_of(&item) else {
            continue;
        };
        if name.to_lowercase().contains(needle) {
            found.push(FoundSymbol {
                name,
                kind,
                visible: visible(&item),
                module: file.module.clone(),
                uri: uri.to_owned(),
                range: text::range(file.text.as_str(), trimmed(&item), encoding),
            });
        }
    }
}

/// Who can use the declaration: `pub` says everyone, and `pub(pkg)` its package.
fn visible(item: &Item) -> Visible {
    let Some(visibility) = item.visibility() else {
        return Visible::Module;
    };
    let mut parts = visibility.syntax().children_with_tokens();
    if parts.any(|part| part.kind() == SyntaxKind::LParen) {
        Visible::Package
    } else {
        Visible::Everywhere
    }
}

/// The name and kind of a declaration that has a name.
fn symbol_of(item: &Item) -> Option<(String, OutlineKind)> {
    let (kind, token) = match item {
        Item::Fn(function) => (OutlineKind::Function, function.name()?),
        Item::TypeDecl(declared) => (OutlineKind::Type, declared.name()?),
        Item::Trait(declared) => (OutlineKind::Trait, declared.name()?),
        Item::Effect(declared) => (OutlineKind::Effect, declared.name()?),
        Item::BuiltInType(declared) => (OutlineKind::Type, declared.name()?),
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
        "containerName": symbol.module,
        "location": { "uri": symbol.uri, "range": range },
    })
}
