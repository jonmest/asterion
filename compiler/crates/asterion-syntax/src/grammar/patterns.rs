//! Patterns (section 6).

use std::cell::Cell;

use asterion_spec::SpecRule;

use super::{atoms, types};
use crate::SyntaxKind;
use crate::kind::TokenSet;
use crate::parser::{NameCase, Parser, Spacing};

const LITERALS: TokenSet = TokenSet::new(&[
    SyntaxKind::Integer,
    SyntaxKind::Float,
    SyntaxKind::Char,
    SyntaxKind::TrueKw,
    SyntaxKind::FalseKw,
]);
const NAMES: TokenSet = TokenSet::new(&[
    SyntaxKind::UpperIdent,
    SyntaxKind::LowerIdent,
    SyntaxKind::SelfTypeKw,
]);
const NUMBERS: TokenSet = TokenSet::new(&[SyntaxKind::Integer, SyntaxKind::Float]);

/// Reads a pattern outside of a `let`. A `mut` in it is an error, and read as what was meant.
pub(super) fn pattern(p: &mut Parser<'_>) {
    let start = p.position();
    alternatives(p);
    p.report_mut_in_pattern(p.part_from(start));
}

/// Reads alternatives separated by `|`, also on new lines (GRM-03).
pub(super) fn alternatives(p: &mut Parser<'_>) {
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
            text(p)
        } else if p.at_mut_name() {
            p.bump();
            variable(p)
        } else if let Some(kind) = keyword_atom(p) {
            kind
        } else if at_tag(p) {
            p.bump();
            text(p);
            SyntaxKind::TextPat
        } else if p.at(SyntaxKind::LowerIdent) && p.nth(1) != SyntaxKind::Dot {
            variable(p)
        } else if p.at(SyntaxKind::LParen) {
            p.bump();
            p.list(SyntaxKind::RParen, alternatives);
            SyntaxKind::TuplePat
        } else if p.at(SyntaxKind::LBracket) {
            p.bump();
            p.list(SyntaxKind::RBracket, list_element);
            SyntaxKind::ListPat
        } else if p.at(SyntaxKind::LBrace) {
            fields(p);
            SyntaxKind::RecordPat
        } else if p.at_any(NAMES) {
            named(p)
        } else {
            p.expected("a pattern");
            return None;
        };
        if kind == SyntaxKind::LiteralPat {
            p.skip_range_in_pattern();
        }
        atom.complete(p, kind);
        Some(())
    });
}

/// Whether a string follows a name without a space, as in `path"/orders/${id}"` (LEX-19).
fn at_tag(p: &Parser<'_>) -> bool {
    p.at(SyntaxKind::LowerIdent)
        && matches!(p.nth(1), SyntaxKind::Quote | SyntaxKind::RawQuote)
        && p.spacing(1) == Spacing::Joined
}

/// Reads a string, in which a `${ }` has a name, `_`, or `..`.
fn text(p: &mut Parser<'_>) -> SyntaxKind {
    let has_values = Cell::new(false);
    atoms::string_with(p, |p| {
        has_values.set(true);
        inside_text(p);
    });
    if has_values.get() {
        SyntaxKind::TextPat
    } else {
        SyntaxKind::LiteralPat
    }
}

/// Reads what is in a `${ }` of a pattern (EXP-68).
fn inside_text(p: &mut Parser<'_>) {
    if p.at(SyntaxKind::DotDot) {
        return rest(p);
    }
    let is_alone = p.nth(1) == SyntaxKind::InterpolationEnd;
    if is_alone && (p.at(SyntaxKind::Underscore) || p.at(SyntaxKind::LowerIdent)) {
        return atom(p);
    }
    p.error(
        SpecRule::EXP_68,
        "only a new name, `_`, or `..` can be in the `${ }` of a pattern",
    );
    let skipped = p.start();
    p.skip_until(TokenSet::new(&[]));
    skipped.complete(p, SyntaxKind::Error);
}

/// Reads `name` or `name @ pattern`.
fn variable(p: &mut Parser<'_>) -> SyntaxKind {
    p.check_bound_name();
    p.bump();
    if p.eat(SyntaxKind::At) {
        atom(p);
    }
    SyntaxKind::BindPat
}

/// Reads a keyword pattern: a type-like pattern or a keyword used as the name of a variable.
fn keyword_atom(p: &mut Parser<'_>) -> Option<SyntaxKind> {
    if p.at(SyntaxKind::SelfTypeKw)
        && matches!(
            p.nth(1),
            SyntaxKind::Dot | SyntaxKind::LParen | SyntaxKind::LBrace
        )
    {
        return Some(named(p));
    }
    if !p.current().is_keyword_token() {
        return None;
    }
    if p.recovered_case() == Some(NameCase::Upper) {
        return Some(named(p));
    }
    p.keyword_as_name(NameCase::Lower);
    if p.eat(SyntaxKind::At) {
        atom(p);
    }
    Some(SyntaxKind::BindPat)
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
        p.list(SyntaxKind::RParen, alternatives);
        payload.complete(p, SyntaxKind::PatternList);
    }
    SyntaxKind::VariantPat
}

/// Reads a pattern, `..`, or `..rest`.
fn list_element(p: &mut Parser<'_>) {
    if !p.at(SyntaxKind::DotDot) {
        return alternatives(p);
    }
    rest(p);
    expect_last(
        p,
        SyntaxKind::RBracket,
        "`..` has to come last in a pattern",
    );
}

/// Reads `..` or `..rest`.
fn rest(p: &mut Parser<'_>) {
    let rest = p.start();
    p.bump();
    p.skip_third_dot();
    if p.current().is_keyword_token() {
        let case = p.recovered_case().unwrap_or(NameCase::Lower);
        p.keyword_as_name(case);
    } else {
        p.check_bound_name();
        p.eat(SyntaxKind::LowerIdent);
    }
    rest.complete(p, SyntaxKind::RestPat);
}

/// Reports something after `..` in a list with `message`, except for a comma (GRM-19).
pub(super) fn expect_last(p: &mut Parser<'_>, close: SyntaxKind, message: &str) {
    if p.at(SyntaxKind::Comma) && p.nth(1) != close {
        p.error(SpecRule::GRM_19, message);
    }
}

fn fields(p: &mut Parser<'_>) {
    p.bump();
    p.list(SyntaxKind::RBrace, |p| {
        let field = p.start();
        if p.eat(SyntaxKind::DotDot) {
            p.skip_third_dot();
            field.complete(p, SyntaxKind::RestPat);
            expect_last(p, SyntaxKind::RBrace, "`..` has to come last in a pattern");
        } else {
            if p.at_mut_name() {
                p.bump();
            }
            if p.nth(1) != SyntaxKind::Colon {
                p.check_bound_name();
            }
            if !p.expect(SyntaxKind::LowerIdent) {
                return;
            }
            if p.eat(SyntaxKind::Colon) {
                alternatives(p);
            }
            field.complete(p, SyntaxKind::RecordPatField);
        }
    });
}
