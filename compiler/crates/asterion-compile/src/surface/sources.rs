//! What the description of an API reads from the code itself: the path and the version in `api`,
//! and the hash of code that it cannot describe (PRG-25).

use asterion_resolve::{Declaration, SignatureKind, TypeRef};
use asterion_span::{FileId, ItemId};
use asterion_spec::library::names;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::surface::public::View;
use crate::surface::wire::{Place, Unread};

/// The name of the function with the path and the version (PRG-20).
const API: &str = "api";

/// The path and the version of the API in `file`, from `fn api() -> Api { remote.api(...) }`.
pub(super) fn place(view: View<'_>, file: FileId) -> Result<Place, Unread> {
    let declarations = &view.project.file(file).declarations();
    let function = declarations.iter().find_map(|declaration| {
        let ast::Item::Fn(function) = &declaration.syntax else {
            return None;
        };
        is_api(view, declaration, function).then_some(function)
    });
    let function = function.ok_or(Unread::NoFunction)?;
    literal_place(function).ok_or(Unread::OtherShape)
}

/// Whether `function` is `fn api() -> Api` with the `Api` of `std/net/remote`.
fn is_api(view: View<'_>, declaration: &Declaration, function: &ast::Fn) -> bool {
    let is_named = function.name().is_some_and(|name| name.text() == API);
    let Some(signature) = (view.signatures)(declaration.id).filter(|_| is_named) else {
        return false;
    };
    let SignatureKind::Function(function) = &signature.kind else {
        return false;
    };
    let TypeRef::Named(item, _) = &signature.types[function.result].content else {
        return false;
    };
    view.modules
        .is(*item, names::REMOTE_API, view.project.symbols)
}

/// The path and the version of a body that is only `remote.api("...", version: "...")`.
fn literal_place(function: &ast::Fn) -> Option<Place> {
    let body = function.body()?;
    let mut statements = body.statements();
    let (Some(ast::Statement::ExprStmt(only)), None) = (statements.next(), statements.next())
    else {
        return None;
    };
    let Some(ast::Expr::CallExpr(call)) = only.value() else {
        return None;
    };
    let (mut path, mut version) = (None, None);
    for argument in call.arguments()?.arguments() {
        let name = argument.name();
        let name = name.as_ref().map_or("path", SyntaxToken::text);
        let text = || match argument.value() {
            Some(ast::Expr::StringLit(text)) => asterion_resolve::plain_text(&text),
            Some(_) | None => None,
        };
        match name {
            "path" => path = Some(text()?),
            "version" => version = Some(text()?),
            _ => {}
        }
    }
    Some(Place {
        path: path?,
        version: version?,
    })
}

/// The hash of a function, from the tokens after its name (PRG-25).
pub(super) fn function_hash(view: View<'_>, function: ItemId) -> String {
    let Some(declaration) = declaration(view, function) else {
        return hash(&[]);
    };
    let tokens = tokens(&declaration.syntax);
    let name = view.project.text(function.name);
    let after = tokens
        .iter()
        .position(|token| token.kind() == SyntaxKind::LowerIdent && token.text() == name);
    let after = after.map_or(0, |position| position + 1);
    hash(tokens.get(after..).unwrap_or_default())
}

/// The hash of whole declarations, such as implementations that are written by hand.
pub(super) fn declarations_hash(view: View<'_>, items: &[ItemId]) -> String {
    let declarations = items.iter().filter_map(|item| declaration(view, *item));
    let tokens = declarations.flat_map(|declaration| tokens(&declaration.syntax));
    hash(&tokens.collect::<Vec<_>>())
}

/// The function `name` of the file `file`.
pub(super) fn function_named(view: View<'_>, file: FileId, name: &str) -> Option<ItemId> {
    let declarations = view.project.file(file).declarations().iter();
    let mut functions = declarations.filter(|declaration| {
        let ast::Item::Fn(function) = &declaration.syntax else {
            return false;
        };
        function.name().is_some_and(|found| found.text() == name)
    });
    functions.next().map(|declaration| declaration.id)
}

fn declaration(view: View<'_>, item: ItemId) -> Option<&Declaration> {
    let declarations = view.project.file(item.file).declarations().iter();
    let mut found = declarations.filter(|declaration| declaration.id == item);
    found.next()
}

/// The tokens of a declaration without spaces and comments.
fn tokens(item: &ast::Item) -> Vec<SyntaxToken> {
    let tokens = asterion_syntax::descendant_tokens(item.syntax());
    tokens.filter(|token| !token.kind().is_trivia()).collect()
}

/// FNV-1a with 64 bits of the texts of `tokens` with one space between two of them, as 16 hex
/// digits.
fn hash(tokens: &[SyntaxToken]) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET;
    let texts = tokens.iter().map(SyntaxToken::text);
    for (index, text) in texts.enumerate() {
        let space = (index > 0).then_some(b' ');
        for byte in space.into_iter().chain(text.bytes()) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(PRIME);
        }
    }
    format!("{hash:016x}")
}
