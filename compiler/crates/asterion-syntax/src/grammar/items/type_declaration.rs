//! `type` declarations: records, sum types, and names for the outside (section 2, GRM-05, TYP-67, TYP-80).

use asterion_spec::SpecRule;

use crate::SyntaxKind;
use crate::grammar::deriving::{self, Named};
use crate::grammar::items::declarations::generics;
use crate::grammar::{atoms, types};
use crate::parser::{Marker, NameCase, Parser};

pub(super) fn type_declaration(p: &mut Parser<'_>, item: Marker) {
    p.eat_keyword(SyntaxKind::OpaqueKw);
    if !p.eat_keyword(SyntaxKind::TypeKw) {
        p.expected(SyntaxKind::TypeKw.description());
    }
    p.expect(SyntaxKind::UpperIdent);
    generics(p);
    // A type has no name outside. It is read, so that the message can show this type with `names` after
    // its traits (TYP-67).
    outside_name(p);
    if p.expect(SyntaxKind::Eq) {
        if p.at(SyntaxKind::Pipe) || types::starts_variants(p) {
            variant(p);
            while p.at(SyntaxKind::Pipe) {
                variant(p);
            }
        } else if p.at(SyntaxKind::LBrace) {
            fields(p);
        } else if (p.at(SyntaxKind::UpperIdent) || p.recovered_case() == Some(NameCase::Upper))
            && p.nth(1) == SyntaxKind::LParen
        {
            alias_with_content(p);
        } else {
            types::ty(p);
        }
    }
    outside_name(p);
    deriving::deriving(p, Named::One);
    item.complete(p, SyntaxKind::TypeDecl);
}

/// `type A = B(i32)`: a name with `(` cannot be an alias. The writer meant a type with one variant,
/// which needs the `|` (GRM-05), so the rest is read as that variant.
fn alias_with_content(p: &mut Parser<'_>) {
    p.error(
        SpecRule::GRM_05,
        "a type with only one variant needs a `|` before it, as in `type A = | B(...)`; without \
         it, `type A = B` makes `A` another name for the type `B`",
    );
    variant(p);
}

fn variant(p: &mut Parser<'_>) {
    let variant = p.start();
    if p.eat(SyntaxKind::Pipe) {
        p.expect(SyntaxKind::UpperIdent);
    } else {
        // The first variant without a `|` can be on the line after `=`.
        p.expect_anywhere(SyntaxKind::UpperIdent);
    }
    let takes_others = other_names(p);
    if !takes_others {
        outside_name(p);
    }
    let holds = p.continues_with(SyntaxKind::LParen) || p.continues_with(SyntaxKind::LBrace);
    if takes_others && holds {
        p.error(
            SpecRule::TYP_80,
            "`as _` comes at the end of the variant, as in `Other(String) as _`",
        );
    }
    if p.continues_with(SyntaxKind::LParen) {
        types::tuple(p);
    } else if p.continues_with(SyntaxKind::LBrace) {
        fields(p);
    }
    if takes_others || !other_names(p) {
        late_outside_name(p, "`Paid as \"paid\" (i32)`");
    }
    variant.complete(p, SyntaxKind::Variant);
}

fn fields(p: &mut Parser<'_>) {
    let fields = p.start();
    p.bump();
    p.list(SyntaxKind::RBrace, |p| {
        let field = p.start();
        if p.expect(SyntaxKind::LowerIdent) {
            outside_name(p);
            types::annotation(p);
            late_outside_name(p, "`user_id as \"userId\": u32`");
            field.complete(p, SyntaxKind::Field);
        }
    });
    fields.complete(p, SyntaxKind::FieldList);
}

/// Reads `as _`, with which a variant takes every name that the others do not have (TYP-80).
fn other_names(p: &mut Parser<'_>) -> bool {
    if !p.at_word("as") || p.at_new_statement() || p.nth(1) != SyntaxKind::Underscore {
        return false;
    }
    let others = p.start();
    p.bump();
    p.bump();
    others.complete(p, SyntaxKind::OtherNames);
    true
}

/// Reads `as "userId"` after the name of a field or a variant (TYP-67).
fn outside_name(p: &mut Parser<'_>) {
    if !p.at_word("as") || p.at_new_statement() {
        return;
    }
    let outside = p.start();
    p.bump();
    if matches!(p.current(), SyntaxKind::LowerIdent | SyntaxKind::UpperIdent) {
        p.error(
            SpecRule::TYP_67,
            "the name after `as` is a text in quotes, as in `user_id as \"userId\": u32`",
        );
        p.skip_token();
    } else if p.at(SyntaxKind::Underscore) {
        p.error(
            SpecRule::TYP_80,
            "only a variant can have `as _`, which means every name that no other variant of the \
             type has",
        );
        p.skip_token();
    } else {
        atoms::expect_string(p);
    }
    outside.complete(p, SyntaxKind::OutsideName);
}

/// Reports a name for the outside that comes too late. `form` is how it is written.
fn late_outside_name(p: &mut Parser<'_>, form: &str) {
    if !p.at_word("as") || p.at_new_statement() {
        return;
    }
    p.error(
        SpecRule::TYP_67,
        format!("write `as \"...\"` directly after the name, as in {form}"),
    );
    outside_name(p);
}
