//! The hash of code that the description of an API cannot describe (PRG-265).

use asterion_resolve::Declaration;
use asterion_span::{FileId, ItemId};
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::surface::public::View;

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
