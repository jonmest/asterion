//! Types and effect rows (section 3).

use asterion_spec::SpecRule;

use crate::SyntaxKind;
use crate::kind::TokenSet;
use crate::parser::{Marker, NameCase, Parser};

const TYPE_NAME_END: TokenSet = TokenSet::new(&[SyntaxKind::UpperIdent, SyntaxKind::SelfTypeKw]);

/// Types with lowercase names (GRM-09).
const PRIMITIVES: &[&str] = &[
    "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "f32", "f64",
];

/// Reads `: Type`.
pub(super) fn annotation(p: &mut Parser<'_>) {
    if p.at(SyntaxKind::Question) && p.nth(1) == SyntaxKind::Colon {
        p.error(
            SpecRule::GRM_21,
            "a value that may be missing has the type `Option`, as in `note: Option[String]`",
        );
        p.skip_token();
    }
    if p.expect(SyntaxKind::Colon) {
        ty(p);
    }
}

pub(super) fn ty(p: &mut Parser<'_>) {
    p.nested(|p| {
        p.skip_reference();
        let ty = p.start();
        if p.mode().is_some() {
            while let Some(mode) = p.mode() {
                p.bump_as(mode);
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
    optional_row(p, Effects::InType);
    function.complete(p, SyntaxKind::FnType);
}

/// Reads `order.Order`, `Event.Placed`, `order.Event.Placed`, `Self.Item`, or `i32`.
pub(super) fn type_name(p: &mut Parser<'_>) {
    let name = p.start();
    let mut has_module = false;
    loop {
        let is_module = p.at(SyntaxKind::LowerIdent)
            || p.current().is_keyword_token() && p.recovered_case() == Some(NameCase::Lower);
        if !is_module || p.nth(1) != SyntaxKind::Dot {
            break;
        }
        if p.at(SyntaxKind::LowerIdent) {
            p.bump();
        } else {
            p.keyword_name(NameCase::Lower);
        }
        p.bump();
        has_module = true;
    }
    if p.at_any(TYPE_NAME_END) {
        p.bump();
        if p.at(SyntaxKind::Dot) && p.nth(1) == SyntaxKind::UpperIdent {
            p.bump();
            p.bump();
        }
    } else if p.at(SyntaxKind::LowerIdent) {
        if !PRIMITIVES.contains(&p.current_text()) {
            if let Some(meant) = p.meant_type() {
                let written = p.current_text();
                let message = format!("there is no type `{written}`; write `{meant}`");
                p.error_meant(SpecRule::LEX_08, message, meant);
            } else {
                let message = "the names of types start with an uppercase letter";
                p.error(SpecRule::LEX_08, message);
            }
        }
        p.bump();
    } else if p.current().is_keyword_token() {
        p.keyword_name(NameCase::Upper);
        if p.at(SyntaxKind::Dot) && p.nth(1) == SyntaxKind::UpperIdent {
            p.bump();
            p.bump();
        }
    } else if p.at(SyntaxKind::Underscore) {
        let message = "`_` is not a type; write the type itself, as in `Array[i32]`";
        p.error(SpecRule::GRM_21, message);
        p.skip_token();
        if !has_module {
            return;
        }
    } else {
        p.expected("a type");
        if !has_module {
            return;
        }
    }
    name.complete(p, SyntaxKind::TypeName);
}

pub(super) fn type_arguments(p: &mut Parser<'_>) {
    let Some(close) = p.type_brackets("Array[i32]") else {
        return;
    };
    let arguments = p.start();
    p.bump();
    p.list(close, ty);
    arguments.complete(p, SyntaxKind::TypeArgs);
}

/// Where a row is written, which decides whether several effects need parentheses (GRM-22).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Effects {
    /// After a declaration or a closure, where the list ends at the body.
    Listed,
    /// In a function type, where commas could also belong to the code around it.
    InType,
}

/// Reads `does Http, Log` if it is there.
pub(super) fn optional_row(p: &mut Parser<'_>, effects: Effects) {
    if p.eat_on_line(SyntaxKind::DoesKw) {
        row(p, effects);
    } else if p.at(SyntaxKind::Slash) && !p.at_new_statement() {
        p.error(
            SpecRule::EFF_04,
            "effects go after `does`, as in `does Http`",
        );
        p.bump();
        row(p, effects);
    }
}

/// Reads `Http, Log`, `(Http, Log)`, or `()`.
pub(super) fn row(p: &mut Parser<'_>, effects: Effects) {
    let row = p.start();
    if p.at(SyntaxKind::LParen) {
        p.bump();
        p.list(SyntaxKind::RParen, effect_ref);
    } else if p.at(SyntaxKind::LBrace) {
        p.error(
            SpecRule::GRM_22,
            "effects need no braces, as in `does Http, Log`",
        );
        p.bump();
        p.list(SyntaxKind::RBrace, effect_ref);
    } else {
        effect_ref(p);
        while effects == Effects::Listed && p.eat_on_line(SyntaxKind::Comma) {
            effect_ref(p);
        }
    }
    row.complete(p, SyntaxKind::Row);
}

pub(super) fn effect_ref(p: &mut Parser<'_>) {
    let effect = p.start();
    type_name(p);
    type_arguments(p);
    effect.complete(p, SyntaxKind::EffectRef);
}

/// Whether a sum type begins here without a `|`: a variant that is followed by `|` (GRM-05).
/// Without that `|` it is the type of an alias.
pub(super) fn starts_variants(p: &Parser<'_>) -> bool {
    let keyword_name = p.current().is_keyword_token()
        && !matches!(p.current(), SyntaxKind::SelfTypeKw | SyntaxKind::FnKw);
    let is_name = p.at(SyntaxKind::UpperIdent) || keyword_name;
    if !is_name {
        return false;
    }
    let is_open = |kind| matches!(kind, SyntaxKind::LParen | SyntaxKind::LBrace);
    let is_close = |kind| matches!(kind, SyntaxKind::RParen | SyntaxKind::RBrace);
    let mut ahead = 1;
    // Its name for the outside: `as "open"`.
    if p.nth(1) == SyntaxKind::LowerIdent && p.nth(2) == SyntaxKind::Quote {
        ahead = 3;
        while !matches!(p.nth(ahead), SyntaxKind::Quote | SyntaxKind::EndOfFile) {
            ahead += 1;
        }
        ahead += 1;
    }
    let mut depth = 0_usize;
    // What a variant holds is in brackets after its name.
    while is_open(p.nth(ahead)) || depth > 0 {
        let kind = p.nth(ahead);
        if kind == SyntaxKind::EndOfFile {
            return false;
        }
        if is_open(kind) {
            depth += 1;
        } else if is_close(kind) {
            depth = depth.saturating_sub(1);
        }
        ahead += 1;
        if depth == 0 {
            break;
        }
    }
    // It takes all other names: `as _`. It is not the last variant, which is reported later.
    if p.nth(ahead) == SyntaxKind::LowerIdent && p.nth(ahead + 1) == SyntaxKind::Underscore {
        ahead += 2;
    }
    p.nth(ahead) == SyntaxKind::Pipe
}
