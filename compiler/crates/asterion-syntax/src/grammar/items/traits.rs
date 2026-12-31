//! Traits, names for several traits, and implementations (section 2, TYP-101).

use asterion_spec::SpecRule;

use crate::SyntaxKind;
use crate::grammar::items::declarations::{Body, bounds, generics, member, members};
use crate::grammar::{SEMICOLON_OR_COMMA, types};
use crate::kind::TokenSet;
use crate::parser::{Marker, Parser};

/// What an associated type consists of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssociatedType {
    /// `type Item`, in a trait.
    Name,
    /// `type Item = X`, in an `impl`.
    NameAndValue,
}

pub(super) fn trait_declaration(p: &mut Parser<'_>, item: Marker) {
    p.bump_as(SyntaxKind::TraitKw);
    p.expect(SyntaxKind::UpperIdent);
    if p.continues_with(SyntaxKind::LBracket) {
        p.error(
            SpecRule::TYP_38,
            "traits cannot have type parameters; use an associated type",
        );
        generics(p);
    }
    if p.eat(SyntaxKind::Colon) {
        bounds(p);
        if p.at(SyntaxKind::Eq) {
            p.error(
                SpecRule::TYP_101,
                "a name for several traits has no `:`; write all of them after the `=`",
            );
        }
    }
    if p.eat_on_line(SyntaxKind::Eq) {
        trait_parts(p);
    } else {
        trait_members(p, AssociatedType::Name, Body::Optional);
    }
    item.complete(p, SyntaxKind::Trait);
}

/// The traits after the `=` of `trait Codec = Encode + Decode` (TYP-101).
fn trait_parts(p: &mut Parser<'_>) {
    let parts = p.start();
    let mut count = 0;
    loop {
        types::type_name(p);
        count += 1;
        if p.continues_with(SyntaxKind::LBracket) {
            p.error(
                SpecRule::TYP_101,
                "a name for several traits cannot say `[Item = ...]`; write that where the name is \
                 used, as in `T: Name + Iter[Item = i32]`",
            );
            skip_brackets(p);
        }
        if !p.eat(SyntaxKind::Plus) {
            break;
        }
    }
    if count == 1 {
        p.error(
            SpecRule::TYP_101,
            "a name for several traits needs at least two of them, as in `trait Codec = Encode + \
             Decode`",
        );
    }
    if p.continues_with(SyntaxKind::LBrace) {
        p.error(
            SpecRule::TYP_101,
            "a name for several traits has no functions; a trait that requires others is written \
             `trait Name: A + B { ... }`",
        );
        let mistake = p.start();
        trait_members(p, AssociatedType::Name, Body::Optional);
        mistake.complete(p, SyntaxKind::Error);
    }
    parts.complete(p, SyntaxKind::TraitParts);
}

/// Skips `[Item = i32]`, which was reported.
fn skip_brackets(p: &mut Parser<'_>) {
    let mistake = p.start();
    p.bump();
    p.skip_until(TokenSet::new(&[SyntaxKind::RBracket]));
    p.eat(SyntaxKind::RBracket);
    mistake.complete(p, SyntaxKind::Error);
}

pub(super) fn implementation(p: &mut Parser<'_>, item: Marker) {
    p.bump_as(SyntaxKind::ImplKw);
    generics(p);
    let name = p.current_text().to_owned();
    types::type_name(p);
    // As an `impl` of a trait, one without a trait would have more mistakes.
    let kind = if name.starts_with(char::is_alphabetic) && p.at_impl_without_trait() {
        p.report_impl_without_trait(&name);
        if p.at(SyntaxKind::LBracket) {
            types::type_arguments(p);
        }
        SyntaxKind::Error
    } else {
        if p.expect(SyntaxKind::ForKw) {
            types::ty(p);
        }
        SyntaxKind::Impl
    };
    trait_members(p, AssociatedType::NameAndValue, Body::Required);
    item.complete(p, kind);
}

fn trait_members(p: &mut Parser<'_>, associated: AssociatedType, body: Body) {
    members(p, |p| {
        if p.at_keyword(SyntaxKind::TypeKw) {
            associated_type(p, associated);
        } else {
            member(p, body);
        }
        p.separator(SEMICOLON_OR_COMMA, SyntaxKind::RBrace);
    });
}

fn associated_type(p: &mut Parser<'_>, content: AssociatedType) {
    let associated = p.start();
    p.bump_as(SyntaxKind::TypeKw);
    let name = p.current_text().to_owned();
    p.expect(SyntaxKind::UpperIdent);
    if content == AssociatedType::NameAndValue {
        if p.expect(SyntaxKind::Eq) {
            types::ty(p);
        }
    } else if p.at(SyntaxKind::Colon) {
        let mistake = p.start();
        p.skip_bound_of_associated_type(&name);
        bounds(p);
        mistake.complete(p, SyntaxKind::Error);
    }
    associated.complete(p, SyntaxKind::AssocType);
}
