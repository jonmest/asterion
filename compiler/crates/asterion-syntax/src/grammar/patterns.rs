//! Patterns (section 6).

use asterion_spec::SpecRule;

use super::{atoms, types};
use crate::SyntaxKind;
use crate::kind::TokenSet;
use crate::parser::Parser;

const LITERALS: TokenSet = TokenSet::new(&[
    SyntaxKind::Integer,
    SyntaxKind::Float,
    SyntaxKind::Char,
    SyntaxKind::TrueKw,
    SyntaxKind::FalseKw,
]);
const NUMBERS: TokenSet = TokenSet::new(&[SyntaxKind::Integer, SyntaxKind::Float]);

/// Reads alternatives separated by `|`, also on new lines (GRM-03).
pub(super) fn pattern(p: &mut Parser<'_>) {
    let pattern = p.start();
    let mut has_alternatives = p.eat(SyntaxKind::Pipe);
    atom(p);
    while p.eat(SyntaxKind::Pipe) {
        has_alternatives = true;
        atom(p);
    }
    if has_alternatives {
        pattern.complete(p, SyntaxKind::OrPat);
    }
}

pub(super) fn atom(p: &mut Parser<'_>) {
    p.nested(|p| {
        let atom = p.start();
        let kind = if p.eat(SyntaxKind::Underscore) {
            SyntaxKind::WildcardPat
        } else if p.eat(SyntaxKind::Minus) {
            if p.at_any(NUMBERS) {
                p.bump();
            } else {
                p.expected("a number");
            }
            SyntaxKind::LiteralPat
        } else if p.at_any(LITERALS) {
            p.bump();
            SyntaxKind::LiteralPat
        } else if p.at(SyntaxKind::Quote) || p.at(SyntaxKind::RawQuote) {
            atoms::expect_string(p);
            SyntaxKind::LiteralPat
        } else if p.at(SyntaxKind::LowerIdent) && p.nth(1) != SyntaxKind::Dot {
            p.bump();
            if p.eat(SyntaxKind::At) {
                self::atom(p);
            }
            SyntaxKind::BindPat
        } else if p.at(SyntaxKind::LParen) {
            p.bump();
            p.list(SyntaxKind::RParen, pattern);
            SyntaxKind::TuplePat
        } else if p.at(SyntaxKind::LBrace) {
            fields(p);
            SyntaxKind::RecordPat
        } else if p.at(SyntaxKind::UpperIdent) || p.at(SyntaxKind::LowerIdent) {
            named(p)
        } else {
            p.expected("a pattern");
            return None;
        };
        atom.complete(p, kind);
        Some(())
    });
}

/// Reads `None`, `Some(x)`, or `Order { id, .. }`.
fn named(p: &mut Parser<'_>) -> SyntaxKind {
    types::type_name(p);
    if p.continues_with(SyntaxKind::LBrace) {
        fields(p);
        return SyntaxKind::RecordPat;
    }
    if p.continues_with(SyntaxKind::LParen) {
        let payload = p.start();
        p.bump();
        p.list(SyntaxKind::RParen, pattern);
        payload.complete(p, SyntaxKind::PatternList);
    }
    SyntaxKind::VariantPat
}

fn fields(p: &mut Parser<'_>) {
    p.bump();
    p.list(SyntaxKind::RBrace, |p| {
        let field = p.start();
        if p.eat(SyntaxKind::DotDot) {
            field.complete(p, SyntaxKind::RestPat);
            if !p.at(SyntaxKind::RBrace) && p.nth(1) != SyntaxKind::RBrace {
                p.error(SpecRule::GRM_19, "`..` goes last in a pattern");
            }
        } else if p.expect(SyntaxKind::LowerIdent) {
            if p.eat(SyntaxKind::Colon) {
                pattern(p);
            }
            field.complete(p, SyntaxKind::RecordPatField);
        }
    });
}
