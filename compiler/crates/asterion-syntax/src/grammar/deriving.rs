//! `deriving` after a type or an effect (section 2).

use asterion_spec::SpecRule;

use super::{atoms, types};
use crate::SyntaxKind;
use crate::kind::TokenSet;
use crate::parser::Parser;

/// What a derived name may have in `( )` after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Named {
    /// A function and how names are written, as in `Decode(parse, names: "camelCase")` of a type
    /// (MOD-21, TYP-67).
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
                ok = match named {
                    Named::One => function_and_style(p, &trait_name),
                    Named::Several => {
                        p.list(SyntaxKind::RParen, operation);
                        true
                    }
                };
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

/// One of the names in `Remote(list, stats)`.
fn operation(p: &mut Parser<'_>) {
    p.expect(SyntaxKind::LowerIdent);
}

/// What stands after `(` of a derived trait of a type, and the `)` after it: the function, the style of
/// the names, or both in this order. Returns whether it fits.
fn function_and_style(p: &mut Parser<'_>, trait_name: &str) -> bool {
    if p.at(SyntaxKind::Quote) {
        p.error(
            SpecRule::TYP_67,
            format!(
                "how names are written outside has `names` before it, as in `{trait_name}(names: \
                 \"camelCase\")`"
            ),
        );
        return skip_rest(p);
    }
    if !at_label(p, 0) {
        p.expect(SyntaxKind::LowerIdent);
        if p.at(SyntaxKind::Comma) && p.nth(1) == SyntaxKind::LowerIdent && !at_label(p, 1) {
            p.error(
                SpecRule::MOD_21,
                "`Decode( )` on a type takes the one function that checks the value; only \
                 `Remote( )` on an effect takes several names",
            );
            return skip_rest(p);
        }
        if p.at(SyntaxKind::Comma) && at_label(p, 1) {
            p.bump();
        }
    }
    if at_label(p, 0) {
        style(p);
        if p.at(SyntaxKind::Comma) && p.nth(1) == SyntaxKind::LowerIdent {
            p.error(
                SpecRule::TYP_67,
                format!(
                    "`names` comes last, after the function that checks the values, as in \
                     `{trait_name}(checked, names: \"camelCase\")`"
                ),
            );
            return skip_rest(p);
        }
    }
    p.expect(SyntaxKind::RParen) || skip_rest(p)
}

/// Whether `names:` stands `ahead` tokens after this one, or another word with a `:`.
fn at_label(p: &Parser<'_>, ahead: usize) -> bool {
    p.nth(ahead) == SyntaxKind::LowerIdent && p.nth(ahead + 1) == SyntaxKind::Colon
}

/// Reads `names: "camelCase"` (TYP-67).
fn style(p: &mut Parser<'_>) {
    let style = p.start();
    if !p.at_word("names") {
        let message = format!(
            "`{}` means nothing here; how a trait writes names outside is `names: \"camelCase\"`",
            p.current_text()
        );
        p.error(SpecRule::TYP_67, message);
    }
    p.bump();
    p.bump();
    if matches!(p.current(), SyntaxKind::LowerIdent | SyntaxKind::UpperIdent) {
        p.error(
            SpecRule::TYP_67,
            "how names are written is a text in quotes, as in `names: \"camelCase\"`",
        );
        p.skip_token();
    } else {
        atoms::expect_string(p);
    }
    style.complete(p, SyntaxKind::NameStyle);
}

/// Skips what is left before the `)`, after a mistake that was reported.
fn skip_rest(p: &mut Parser<'_>) -> bool {
    p.skip_until(TokenSet::new(&[SyntaxKind::RParen]));
    p.eat(SyntaxKind::RParen);
    false
}
