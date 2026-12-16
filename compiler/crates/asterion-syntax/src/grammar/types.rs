//! Types and effect rows (section 3).

use asterion_spec::SpecRule;

use crate::SyntaxKind;
use crate::kind::TokenSet;
use crate::parser::{Context, Marker, Parser};

const MODES: TokenSet = TokenSet::new(&[
    SyntaxKind::LocalKw,
    SyntaxKind::KeptKw,
    SyntaxKind::UniqueKw,
    SyntaxKind::OnceKw,
]);
const TYPE_NAME_END: TokenSet = TokenSet::new(&[SyntaxKind::UpperIdent, SyntaxKind::SelfTypeKw]);

/// Types with lowercase names (GRM-09).
const PRIMITIVES: &[&str] = &[
    "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "f32", "f64",
];

pub(super) fn at_mode(p: &Parser<'_>) -> bool {
    p.at_any(MODES)
}

/// Reads `: Type`.
pub(super) fn annotation(p: &mut Parser<'_>) {
    if p.expect(SyntaxKind::Colon) {
        ty(p);
    }
}

pub(super) fn ty(p: &mut Parser<'_>) {
    p.nested(|p| {
        let ty = p.start();
        if at_mode(p) {
            while at_mode(p) {
                p.bump();
            }
            self::ty(p);
            ty.complete(p, SyntaxKind::ModeType);
        } else if p.at(SyntaxKind::LParen) {
            tuple(p);
        } else if p.at(SyntaxKind::FnKw) {
            function_type(p, ty);
        } else {
            type_name(p);
            type_arguments(p);
            ty.complete(p, SyntaxKind::PathType);
        }
        Some(())
    });
}

/// `(A, B)`, or a type in parentheses.
pub(super) fn tuple(p: &mut Parser<'_>) {
    let tuple = p.start();
    if p.expect(SyntaxKind::LParen) {
        p.list(SyntaxKind::RParen, ty);
    }
    tuple.complete(p, SyntaxKind::TupleType);
}

fn function_type(p: &mut Parser<'_>, function: Marker) {
    p.bump();
    tuple(p);
    if p.expect(SyntaxKind::Arrow) {
        ty(p);
    }
    optional_row(p);
    function.complete(p, SyntaxKind::FnType);
}

/// Reads `order.Order`, `Event.Placed`, `Self.Item`, or `i32`.
pub(super) fn type_name(p: &mut Parser<'_>) {
    let name = p.start();
    let mut has_module = false;
    while p.at(SyntaxKind::LowerIdent) && p.nth(1) == SyntaxKind::Dot {
        p.bump();
        p.bump();
        has_module = true;
    }
    if p.at_any(TYPE_NAME_END) {
        p.bump();
        let has_variant = p.at(SyntaxKind::Dot) && p.nth(1) == SyntaxKind::UpperIdent;
        if !has_module && has_variant {
            p.bump();
            p.bump();
        }
    } else if p.at(SyntaxKind::LowerIdent) {
        if !PRIMITIVES.contains(&p.current_text()) {
            p.error(
                SpecRule::LEX_08,
                "the names of types start with an uppercase letter",
            );
        }
        p.bump();
    } else {
        p.expected("a type");
        if !has_module {
            return;
        }
    }
    name.complete(p, SyntaxKind::TypeName);
}

pub(super) fn type_arguments(p: &mut Parser<'_>) {
    if !p.continues_with(SyntaxKind::LBracket) {
        return;
    }
    let arguments = p.start();
    p.bump();
    p.list(SyntaxKind::RBracket, |p| {
        if p.at(SyntaxKind::LBrace) {
            row(p);
        } else {
            ty(p);
        }
    });
    arguments.complete(p, SyntaxKind::TypeArgs);
}

/// Reads `/ {Http}` if it is there.
pub(super) fn optional_row(p: &mut Parser<'_>) {
    if p.eat(SyntaxKind::Slash) {
        row(p);
    }
}

pub(super) fn row(p: &mut Parser<'_>) {
    let row = p.start();
    if p.eat(SyntaxKind::UpperIdent) {
        if p.at(SyntaxKind::LBracket) || p.at(SyntaxKind::Dot) {
            p.error(SpecRule::GRM_08, "effects go in braces, as in `/ {Http}`");
        }
    } else if p.expect(SyntaxKind::LBrace) {
        p.within(Context::BRACKETS, effects);
        p.expect_anywhere(SyntaxKind::RBrace);
    }
    row.complete(p, SyntaxKind::Row);
}

fn effects(p: &mut Parser<'_>) {
    const ROW_END: TokenSet = TokenSet::new(&[SyntaxKind::RBrace, SyntaxKind::Pipe]);
    while !p.at_any(ROW_END) && !p.at_end() {
        effect_ref(p);
        if !p.eat(SyntaxKind::Comma) {
            break;
        }
    }
    if p.eat(SyntaxKind::Pipe) {
        p.expect(SyntaxKind::UpperIdent);
    }
    if !p.at(SyntaxKind::RBrace) {
        p.expected("`,` or `}`");
        p.skip_until(TokenSet::new(&[]));
    }
}

pub(super) fn effect_ref(p: &mut Parser<'_>) {
    let effect = p.start();
    type_name(p);
    type_arguments(p);
    effect.complete(p, SyntaxKind::EffectRef);
}
