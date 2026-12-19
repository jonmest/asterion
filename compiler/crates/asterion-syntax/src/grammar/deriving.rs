//! `deriving` after a type or an effect (section 2).

use super::types;
use crate::SyntaxKind;
use crate::parser::Parser;

/// How many names a derived name may take in `( )` after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Named {
    /// One function, as in `Decode(parse)` of a type (MOD-21).
    One,
    /// Operations, as in `Remote(list, stats)` of an effect (PRG-21).
    Several,
}

pub(super) fn deriving(p: &mut Parser<'_>, named: Named) {
    if !p.at(SyntaxKind::DerivingKw) {
        return;
    }
    let deriving = p.start();
    p.bump();
    if p.expect(SyntaxKind::LParen) {
        p.list(SyntaxKind::RParen, |p| {
            let derived = p.start();
            types::type_name(p);
            if p.eat(SyntaxKind::LParen) {
                derived_names(p, named);
            }
            derived.complete(p, SyntaxKind::DerivedTrait);
        });
    }
    deriving.complete(p, SyntaxKind::DerivingClause);
}

/// The names after `(` of a derived name, and the `)` after them.
fn derived_names(p: &mut Parser<'_>, named: Named) {
    match named {
        Named::One => {
            p.expect(SyntaxKind::LowerIdent);
            p.expect(SyntaxKind::RParen);
        }
        Named::Several => {
            p.list(SyntaxKind::RParen, |p| {
                p.expect(SyntaxKind::LowerIdent);
            });
        }
    }
}
