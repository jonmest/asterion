//! Files and declarations (section 2).

use asterion_spec::SpecRule;

use super::deriving::{self, Named};
use super::{SEMICOLON, SEMICOLON_OR_COMMA, atoms, expressions, foreign, statements, types};
use crate::SyntaxKind;
use crate::kind::TokenSet;
use crate::parser::{Context, Marker, NameCase, Parser};

type Declaration = fn(&mut Parser<'_>, Marker);

const DECLARATIONS: &[(SyntaxKind, Declaration)] = &[
    (SyntaxKind::FnKw, |p, item| {
        function(p, item, Body::Required);
    }),
    (SyntaxKind::TypeKw, type_declaration),
    (SyntaxKind::OpaqueKw, type_declaration),
    (SyntaxKind::TraitKw, trait_declaration),
    (SyntaxKind::EffectKw, effect),
    (SyntaxKind::LetKw, constant),
    (SyntaxKind::ImplKw, implementation),
    (SyntaxKind::ExternKw, foreign::extern_block),
    (SyntaxKind::TestKw, test),
];

/// Declarations that have no visibility of their own.
const WITHOUT_VISIBILITY: TokenSet =
    TokenSet::new(&[SyntaxKind::ImplKw, SyntaxKind::ExternKw, SyntaxKind::TestKw]);

/// Whether a function has a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Body {
    Required,
    Optional,
    Forbidden,
}

/// What an associated type consists of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssociatedType {
    /// `type Item`, in a trait.
    Name,
    /// `type Item = X`, in an `impl`.
    NameAndValue,
}

/// Whether a declaration starts here. A `let` is a statement in a fragment, and so is a closure.
pub(super) fn at_item(p: &Parser<'_>) -> bool {
    p.at_declaration_word() || p.at(SyntaxKind::FnKw) && !p.at_closure()
}

pub(super) fn item(p: &mut Parser<'_>) {
    if p.at_keyword(SyntaxKind::ImportKw) {
        let start = p.start();
        return import(p, start);
    }
    p.skip_declaration_word();
    let item = p.start();
    let has_visibility = p.at_keyword(SyntaxKind::PubKw);
    if has_visibility {
        visibility(p);
        if p.at_keyword(SyntaxKind::ImportKw) {
            return import(p, item);
        }
    }
    p.begin_declarations();
    if has_visibility {
        if WITHOUT_VISIBILITY.contains(p.declaration_word()) {
            let message = format!("{} cannot have `pub`", p.declaration_word().description());
            p.error(SpecRule::MOD_11, message);
        }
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

/// An import, whose visibility was read if it has one: `pub import yaml/parser with parse`.
fn import(p: &mut Parser<'_>, import: Marker) {
    if p.has_declarations() {
        p.error(SpecRule::MOD_07, "imports go before all declarations");
    }
    p.bump_as(SyntaxKind::ImportKw);
    p.report_import_braces();
    p.expect(SyntaxKind::LowerIdent);
    while p.eat(SyntaxKind::Slash) {
        p.expect(SyntaxKind::LowerIdent);
    }
    if p.at(SyntaxKind::Dot) && p.nth(1) == SyntaxKind::Star {
        p.error(
            SpecRule::MOD_09,
            "list the names to import, as in `with Order, confirm`",
        );
    } else if p.at(SyntaxKind::Dot) {
        // The form that the language had before.
        p.error(
            SpecRule::MOD_08,
            "the names of an import go after `with`, as in `import domain/order with Order`",
        );
    }
    if p.at_word("as") && !p.at_new_statement() {
        p.bump();
        p.expect(SyntaxKind::LowerIdent);
    }
    // `with` continues a line, also at the start of the next one.
    if p.eat(SyntaxKind::WithKw) {
        imported_names(p);
    }
    import.complete(p, SyntaxKind::Import);
}

/// The names after `with`. A `,` at the end of a line goes on with the next line.
fn imported_names(p: &mut Parser<'_>) {
    if p.at(SyntaxKind::Star) {
        return p.error(
            SpecRule::MOD_09,
            "list the names to import, as in `with Order, confirm`",
        );
    }
    p.report_import_braces();
    let list = p.start();
    loop {
        let name = p.start();
        let is_name = if p.current().is_keyword_token() {
            let case = p.recovered_case().unwrap_or(NameCase::Lower);
            p.keyword_as_name(case);
            true
        } else {
            p.eat(SyntaxKind::UpperIdent) || p.eat(SyntaxKind::LowerIdent)
        };
        if !is_name {
            p.expected("a name to import");
        }
        name.complete(p, SyntaxKind::ImportName);
        if !is_name || !p.eat_on_line(SyntaxKind::Comma) {
            break;
        }
    }
    list.complete(p, SyntaxKind::ImportList);
}

pub(super) fn visibility(p: &mut Parser<'_>) {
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

pub(super) fn function(p: &mut Parser<'_>, function: Marker, body: Body) {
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
                "a function that is only declared here has no body",
            );
        }
        statements::function_body(p);
    }
    function.complete(p, SyntaxKind::Fn);
}

/// A function without a body.
pub(super) fn signature(p: &mut Parser<'_>) {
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
            "modes go before the type, as in `items: local Items`",
        );
    }
    let name = p.current_text().to_owned();
    if p.expect(SyntaxKind::LowerIdent) {
        if p.continues_with(SyntaxKind::Colon) {
            types::annotation(p);
        } else {
            let message = format!("the parameter `{name}` needs a type, as in `{name}: i32`");
            p.error(SpecRule::TYP_16, message);
        }
        // A default value (EXP-08). Which values may be one is checked when names are resolved.
        if p.continues_with(SyntaxKind::Eq) {
            p.bump();
            expressions::expr(p);
        }
        param.complete(p, SyntaxKind::Param);
    }
}

fn generics(p: &mut Parser<'_>) {
    let Some(close) = p.type_brackets("fn first[T](items: Array[T])") else {
        return;
    };
    let generics = p.start();
    p.bump();
    p.list(close, |p| {
        let param = p.start();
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

fn bounds(p: &mut Parser<'_>) {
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

fn type_declaration(p: &mut Parser<'_>, item: Marker) {
    p.eat_keyword(SyntaxKind::OpaqueKw);
    if !p.eat_keyword(SyntaxKind::TypeKw) {
        p.expected(SyntaxKind::TypeKw.description());
    }
    p.expect(SyntaxKind::UpperIdent);
    generics(p);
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
    deriving::deriving(p, Named::One);
    item.complete(p, SyntaxKind::TypeDecl);
}

/// `type A = B(i32)`: a name with `(` cannot be an alias. The writer meant a type with one variant,
/// which needs the `|` (GRM-05), so the rest is read as that variant.
fn alias_with_content(p: &mut Parser<'_>) {
    p.error(
        SpecRule::GRM_05,
        "this is another name for a type, which has no `(`; a type with one variant is written \
         `type A = | B(...)`",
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
    if p.continues_with(SyntaxKind::LParen) {
        types::tuple(p);
    } else if p.continues_with(SyntaxKind::LBrace) {
        fields(p);
    }
    variant.complete(p, SyntaxKind::Variant);
}

fn fields(p: &mut Parser<'_>) {
    let fields = p.start();
    p.bump();
    p.list(SyntaxKind::RBrace, |p| {
        let field = p.start();
        if p.expect(SyntaxKind::LowerIdent) {
            types::annotation(p);
            field.complete(p, SyntaxKind::Field);
        }
    });
    fields.complete(p, SyntaxKind::FieldList);
}

fn trait_declaration(p: &mut Parser<'_>, item: Marker) {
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
    }
    trait_members(p, AssociatedType::Name, Body::Optional);
    item.complete(p, SyntaxKind::Trait);
}

fn implementation(p: &mut Parser<'_>, item: Marker) {
    p.bump_as(SyntaxKind::ImplKw);
    generics(p);
    let name = p.current_text().to_owned();
    types::type_name(p);
    // As an `impl` of a trait, one without a trait would have more mistakes.
    let kind = if p.at(SyntaxKind::LBrace) && name.starts_with(char::is_alphabetic) {
        p.report_impl_without_trait(&name);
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

fn signatures(p: &mut Parser<'_>) {
    members(p, |p| {
        member(p, Body::Forbidden);
        p.separator(SEMICOLON_OR_COMMA, SyntaxKind::RBrace);
    });
}

pub(super) fn members(p: &mut Parser<'_>, parse: impl FnMut(&mut Parser<'_>)) {
    let members = p.start();
    if p.expect_anywhere(SyntaxKind::LBrace) {
        p.within(Context::BLOCK, |p| {
            p.repeat_until(SyntaxKind::RBrace, parse);
        });
        p.expect_anywhere(SyntaxKind::RBrace);
    }
    members.complete(p, SyntaxKind::MemberList);
}

fn member(p: &mut Parser<'_>, body: Body) {
    if p.at(SyntaxKind::FnKw) {
        let member = p.start();
        function(p, member, body);
    } else {
        p.expected("`fn`");
    }
}

fn associated_type(p: &mut Parser<'_>, content: AssociatedType) {
    let associated = p.start();
    p.bump_as(SyntaxKind::TypeKw);
    p.expect(SyntaxKind::UpperIdent);
    if content == AssociatedType::NameAndValue && p.expect(SyntaxKind::Eq) {
        types::ty(p);
    }
    associated.complete(p, SyntaxKind::AssocType);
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
