//! The grammar of Asterion (`design/spec/09-grammar.md`), one function for each production.

mod atoms;
mod control;
mod expressions;
mod items;
mod patterns;
mod records;
mod statements;
mod types;

use crate::kind::TokenSet;
use crate::parser::Parser;
use crate::{Entry, SyntaxKind};

/// What separates statements and declarations.
const SEMICOLON: TokenSet = TokenSet::new(&[SyntaxKind::Semicolon]);
/// What separates arms, clauses, and signatures (GRM-04).
const SEMICOLON_OR_COMMA: TokenSet = TokenSet::new(&[SyntaxKind::Semicolon, SyntaxKind::Comma]);

/// Parses everything.
pub(crate) fn root(p: &mut Parser<'_>, entry: Entry) {
    let file = p.start();
    p.repeat_until(
        SyntaxKind::EndOfFile,
        match entry {
            Entry::File => |p| {
                items::item(p);
                p.separator(SEMICOLON, SyntaxKind::EndOfFile);
            },
            Entry::Fragment => |p| {
                if items::at_item(p) {
                    items::item(p);
                } else {
                    statements::statement(p);
                }
                p.separator(SEMICOLON, SyntaxKind::EndOfFile);
            },
            Entry::Signatures => |p| {
                items::signature(p);
                p.separator(SEMICOLON, SyntaxKind::EndOfFile);
            },
        },
    );
    file.complete(p, SyntaxKind::SourceFile);
}
