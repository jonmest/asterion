//! `deriving` after a type or an effect (section 2).

use asterion_spec::SpecRule;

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
            let mut ok = true;
            if p.at(SyntaxKind::LParen) {
                let trait_name = p.previous_text().to_owned();
                p.bump();
                ok = derived_names(p, named, &trait_name);
            }
            let kind = if ok {
                SyntaxKind::DerivedTrait
            } else {
                SyntaxKind::Error
            };
            derived.complete(p, kind);
        });
    }
    deriving.complete(p, SyntaxKind::DerivingClause);
}

/// The names after `(` of a derived name, and the `)` after them. Returns whether the names fit.
fn derived_names(p: &mut Parser<'_>, named: Named, trait_name: &str) -> bool {
    match named {
        Named::One => {
            p.expect(SyntaxKind::LowerIdent);
            if p.at(SyntaxKind::Comma) && p.nth(1) == SyntaxKind::LowerIdent {
                let (rule, message) = if matches!(trait_name, "Decode" | "Codec") {
                    (
                        SpecRule::MOD_21,
                        "`Decode( )` on a type takes the one function that checks the value; \
                         only `Remote( )` on an effect takes several names",
                    )
                } else {
                    (
                        SpecRule::TYP_24,
                        "after a derived trait on a type, `( )` takes at most one function; only \
                         `Remote( )` on an effect takes several names",
                    )
                };
                p.error(rule, message);
                while p.eat(SyntaxKind::Comma) {
                    p.expect(SyntaxKind::LowerIdent);
                }
                p.expect(SyntaxKind::RParen);
                return false;
            }
            p.expect(SyntaxKind::RParen);
            true
        }
        Named::Several => {
            p.list(SyntaxKind::RParen, |p| {
                p.expect(SyntaxKind::LowerIdent);
            });
            true
        }
    }
}
