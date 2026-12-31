//! Files and declarations (section 2).

use asterion_spec::SpecRule;

use crate::SyntaxKind;
use crate::grammar::deriving::{self, Named};
use crate::grammar::items::imports;
use crate::grammar::items::traits;
use crate::grammar::items::type_declaration::type_declaration;
use crate::grammar::{
    SEMICOLON, SEMICOLON_OR_COMMA, atoms, expressions, foreign, statements, types,
};
use crate::kind::TokenSet;
use crate::parser::{Context, Marker, NameCase, Parser};

type Declaration = fn(&mut Parser<'_>, Marker);

const DECLARATIONS: &[(SyntaxKind, Declaration)] = &[
    (SyntaxKind::FnKw, |p, item| {
        function(p, item, Body::Required);
    }),
    (SyntaxKind::TypeKw, type_declaration),
    (SyntaxKind::OpaqueKw, type_declaration),
    (SyntaxKind::TraitKw, traits::trait_declaration),
    (SyntaxKind::EffectKw, effect),
    (SyntaxKind::LetKw, constant),
    (SyntaxKind::ImplKw, traits::implementation),
    (SyntaxKind::ExternKw, foreign::extern_block),
    (SyntaxKind::TestKw, test),
];

/// Declarations that have no visibility of their own.
const WITHOUT_VISIBILITY: TokenSet =
    TokenSet::new(&[SyntaxKind::ImplKw, SyntaxKind::ExternKw, SyntaxKind::TestKw]);

/// Whether a function has a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Body {
    Required,
    Optional,
    Forbidden,
}

/// Whether a declaration starts here. A `let` is a statement in a fragment, and so is a closure.
pub(crate) fn at_item(p: &Parser<'_>) -> bool {
    p.at_declaration_word() || p.at(SyntaxKind::FnKw) && !p.at_closure()
}

pub(crate) fn item(p: &mut Parser<'_>) {
    if p.at_keyword(SyntaxKind::ImportKw) {
        let start = p.start();
        return imports::import(p, start);
    }
    p.skip_declaration_word();
    let item = p.start();
    let has_visibility = p.at_keyword(SyntaxKind::PubKw);
    if has_visibility {
        visibility(p);
        if p.at_keyword(SyntaxKind::ImportKw) {
            return imports::import(p, item);
        }
    }
    p.begin_declarations();
    if has_visibility && WITHOUT_VISIBILITY.contains(p.declaration_word()) {
        let message = format!("{} cannot have `pub`", p.declaration_word().description());
        p.error(SpecRule::MOD_11, message);
    }
    let word = p.declaration_word();
    let found = DECLARATIONS.iter().find(|(start, _)| *start == word);
    if let Some((_, declaration)) = found {
        declaration(p, item);
    } else if p.at_foreign_function() {
        p.error(SpecRule::GRM_21, "a function is declared with `fn`");
        function(p, item, Body::Required);
    } else if p.at_word("module") {
        p.error(
            SpecRule::MOD_02,
            "modules cannot be nested; every file is one module",
        );
        p.skip_token();
        p.skip_until(SEMICOLON);
    } else {
        if p.at_word("const") || p.at_word("static") || p.at_word("var") || p.at_word("val") {
            let message = format!(
                "expected a declaration, found {}: a value outside of functions is written \
                 `let name: Type = value`, and one with effects is a function without parameters",
                p.found()
            );
            p.error(SpecRule::GRM_21, message);
        }
        if let Some(advice) = p.foreign_declaration() {
            p.error(SpecRule::GRM_21, advice);
        }
        p.expected("a declaration");
        if has_visibility {
            item.complete(p, SyntaxKind::Error);
        } else {
            p.skip_token();
            p.skip_until(SEMICOLON);
        }
    }
}

pub(crate) fn visibility(p: &mut Parser<'_>) {
    let visibility = p.start();
    p.bump_as(SyntaxKind::PubKw);
    if p.eat_on_line(SyntaxKind::LParen) {
        if p.at_word("pkg") {
            p.bump();
        } else {
            p.error(SpecRule::MOD_11, "expected `pub` or `pub(pkg)`");
        }
        p.expect(SyntaxKind::RParen);
    }
    visibility.complete(p, SyntaxKind::Visibility);
}

pub(crate) fn function(p: &mut Parser<'_>, function: Marker, body: Body) {
    // Also a word of another language, which was reported.
    p.bump_as(SyntaxKind::FnKw);
    p.expect(SyntaxKind::LowerIdent);
    generics(p);
    let params = p.start();
    if p.expect(SyntaxKind::LParen) {
        p.list(SyntaxKind::RParen, param);
    }
    params.complete(p, SyntaxKind::ParamList);
    // A missing result type is reported when the names are resolved, where the value shows which
    // one it is (TYP-16).
    if p.continues_with(SyntaxKind::Arrow) || p.at_result_colon() {
        p.bump_as(SyntaxKind::Arrow);
        types::ty(p);
    }
    types::optional_row(p, types::Effects::Listed);
    let has_body = p.continues_with(SyntaxKind::LBrace) || p.continues_with(SyntaxKind::Eq);
    if body == Body::Required || has_body {
        if body == Body::Forbidden {
            p.error(
                SpecRule::GRM_21,
                "this function is only declared here, so leave out its body: an operation of an \
                 effect gets its code from a handler, and an `extern` function from JavaScript or C",
            );
        }
        statements::function_body(p);
    }
    function.complete(p, SyntaxKind::Fn);
}

/// A function without a body.
pub(crate) fn signature(p: &mut Parser<'_>) {
    member(p, Body::Forbidden);
}

fn param(p: &mut Parser<'_>) {
    let param = p.start();
    if p.current().is_keyword_token() && p.nth(1) == SyntaxKind::Colon {
        p.keyword_as_name(NameCase::Lower);
        types::annotation(p);
        param.complete(p, SyntaxKind::Param);
        return;
    }
    let mode = p.mode();
    if p.nth(usize::from(mode.is_some())) == SyntaxKind::SelfKw {
        if let Some(mode) = mode {
            p.bump_as(mode);
        }
        p.bump();
        param.complete(p, SyntaxKind::SelfParam);
        return;
    }
    p.eat(SyntaxKind::MutKw);
    if p.mode().is_some() {
        return p.error(
            SpecRule::MODE_36,
            "write `local` or `kept` before the type and not before the name, as in `items: local \
             Items`",
        );
    }
    let name = p.current_text().to_owned();
    let is_named = if p.current() == SyntaxKind::Underscore {
        let message = "`_` is not a name for a parameter; if nothing uses it, write a name that \
                       starts with `_`, such as `_unused`";
        p.error_meant(SpecRule::GRM_21, message.to_owned(), "_unused");
        p.bump_as(SyntaxKind::LowerIdent);
        true
    } else {
        p.expect(SyntaxKind::LowerIdent)
    };
    if is_named {
        if p.continues_with(SyntaxKind::Colon) {
            types::annotation(p);
        } else {
            let message = format!("the parameter `{name}` needs a type, as in `{name}: i32`");
            p.error(SpecRule::TYP_16, message);
        }
        // The trait that makes the values of a template (EXP-29). Where it may stand is checked when
        // names are resolved.
        if p.at_word("from") {
            let from = p.start();
            p.bump();
            types::type_name(p);
            from.complete(p, SyntaxKind::ValuesFrom);
        }
        // A default value (EXP-08). Which values may be one is checked when names are resolved.
        if p.continues_with(SyntaxKind::Eq) {
            p.bump();
            expressions::expr(p);
        }
        param.complete(p, SyntaxKind::Param);
    }
}

pub(crate) fn generics(p: &mut Parser<'_>) {
    let Some(close) = p.type_brackets("fn first[T](items: Array[T])") else {
        return;
    };
    let generics = p.start();
    p.bump();
    p.list(close, |p| {
        let param = p.start();
        // `Self.Item: Zero`: what a function of a trait needs of a type that is chosen (TYP-104).
        if p.at(SyntaxKind::SelfTypeKw) {
            types::ty(p);
            if p.expect(SyntaxKind::Colon) {
                bounds(p);
            }
            param.complete(p, SyntaxKind::SelfBound);
            return;
        }
        if p.nth(1) == SyntaxKind::UpperIdent {
            p.eat_keyword(SyntaxKind::OnceKw);
        }
        if !p.expect(SyntaxKind::UpperIdent) {
            return;
        }
        if p.eat(SyntaxKind::Colon) {
            bounds(p);
        }
        param.complete(p, SyntaxKind::GenericParam);
    });
    generics.complete(p, SyntaxKind::GenericParams);
}

pub(super) fn bounds(p: &mut Parser<'_>) {
    loop {
        let bound = p.start();
        types::type_name(p);
        if p.eat_on_line(SyntaxKind::LBracket) {
            p.list(SyntaxKind::RBracket, |p| {
                let binding = p.start();
                if p.expect(SyntaxKind::UpperIdent) && p.expect(SyntaxKind::Eq) {
                    types::ty(p);
                }
                binding.complete(p, SyntaxKind::AssocBinding);
            });
        }
        bound.complete(p, SyntaxKind::Bound);
        if !p.eat(SyntaxKind::Plus) {
            return;
        }
    }
}

fn effect(p: &mut Parser<'_>, item: Marker) {
    p.bump_as(SyntaxKind::EffectKw);
    p.expect(SyntaxKind::UpperIdent);
    generics(p);
    if p.eat_on_line(SyntaxKind::Eq) {
        types::row(p, types::Effects::Listed);
    } else {
        signatures(p);
        deriving::deriving(p, Named::Several);
    }
    item.complete(p, SyntaxKind::Effect);
}

fn signatures(p: &mut Parser<'_>) {
    members(p, |p| {
        member(p, Body::Forbidden);
        p.separator(SEMICOLON_OR_COMMA, SyntaxKind::RBrace);
    });
}

pub(crate) fn members(p: &mut Parser<'_>, parse: impl FnMut(&mut Parser<'_>)) {
    let members = p.start();
    if p.expect_anywhere(SyntaxKind::LBrace) {
        p.within(Context::BLOCK, |p| {
            p.repeat_until(SyntaxKind::RBrace, parse);
        });
        p.expect_anywhere(SyntaxKind::RBrace);
    }
    members.complete(p, SyntaxKind::MemberList);
}

pub(super) fn member(p: &mut Parser<'_>, body: Body) {
    if p.at(SyntaxKind::FnKw) {
        let member = p.start();
        function(p, member, body);
    } else {
        p.expected("`fn`");
    }
}

fn constant(p: &mut Parser<'_>, item: Marker) {
    p.bump();
    if p.at(SyntaxKind::MutKw) && p.nth(1) == SyntaxKind::LowerIdent {
        p.error(
            SpecRule::GRM_21,
            "a value outside of functions never changes, so it has no `mut`; keep what changes in \
             a variable of a function",
        );
        p.skip_token();
    }
    p.expect(SyntaxKind::LowerIdent);
    // A missing type is reported when the names are resolved (TYP-16).
    if p.continues_with(SyntaxKind::Colon) {
        types::annotation(p);
    }
    if p.expect(SyntaxKind::Eq) {
        expressions::expr(p);
    }
    statements::constant_else(p);
    item.complete(p, SyntaxKind::Const);
}

fn test(p: &mut Parser<'_>, item: Marker) {
    p.bump_as(SyntaxKind::TestKw);
    atoms::expect_string(p);
    if p.at(SyntaxKind::DoesKw) {
        p.error(
            SpecRule::MOD_22,
            "a test has a block, as in `test \"name\" { ... }`, and no `does`; handle its \
             effects in the block",
        );
        p.bump();
        types::row(p, types::Effects::Listed);
    }
    statements::test_body(p);
    item.complete(p, SyntaxKind::Test);
}
