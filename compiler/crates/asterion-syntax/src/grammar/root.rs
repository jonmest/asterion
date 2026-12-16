//! Where the grammar starts, and what separates its parts.

use super::{items, statements};
use crate::kind::TokenSet;
use crate::parser::Parser;
use crate::{Entry, SyntaxKind};

/// What separates statements and declarations.
pub(super) const SEMICOLON: TokenSet = TokenSet::new(&[SyntaxKind::Semicolon]);
/// What separates arms, clauses, and signatures (GRM-04).
pub(super) const SEMICOLON_OR_COMMA: TokenSet =
    TokenSet::new(&[SyntaxKind::Semicolon, SyntaxKind::Comma]);

/// Parses everything.
pub(crate) fn root(p: &mut Parser<'_>, entry: Entry) {
    let file = p.start();
    p.repeat_until(SyntaxKind::EndOfFile, |p| {
        match entry {
            Entry::File => items::item(p),
            Entry::Fragment => {
                if items::at_item(p) {
                    items::item(p);
                } else {
                    statements::statement(p);
                }
            }
            Entry::Signatures => items::signature(p),
        }
        p.separator(SEMICOLON, SyntaxKind::EndOfFile);
    });
    file.complete(p, SyntaxKind::SourceFile);
}
