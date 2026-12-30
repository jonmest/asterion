//! `extern` blocks (section 2, FFI-01).

use super::items::{self, Body};
use super::{SEMICOLON_OR_COMMA, atoms};
use crate::SyntaxKind;
use crate::parser::{Marker, Parser};

pub(super) fn extern_block(p: &mut Parser<'_>, item: Marker) {
    p.bump_as(SyntaxKind::ExternKw);
    atoms::expect_string(p);
    if p.at_word("from") {
        p.bump();
        atoms::expect_string(p);
    }
    items::members(p, |p| {
        declaration(p);
        p.separator(SEMICOLON_OR_COMMA, SyntaxKind::RBrace);
    });
    item.complete(p, SyntaxKind::Extern);
}

/// A function or a type of an `extern` block, which MAY have a visibility.
fn declaration(p: &mut Parser<'_>) {
    let has_visibility = p.at_keyword(SyntaxKind::PubKw);
    if !has_visibility && !p.at_keyword(SyntaxKind::TypeKw) {
        return items::signature(p);
    }
    let declaration = p.start();
    if has_visibility {
        items::visibility(p);
    }
    if p.at_keyword(SyntaxKind::TypeKw) {
        built_in_type(p, declaration);
    } else if p.at(SyntaxKind::FnKw) {
        items::function(p, declaration, Body::Forbidden);
    } else {
        p.expected("`fn`");
        declaration.complete(p, SyntaxKind::Error);
    }
}

/// `type Array[T]`, or a type of numbers, whose name is in small letters. Which types there are is checked
/// when names are resolved.
// [TYP-105]
fn built_in_type(p: &mut Parser<'_>, declaration: Marker) {
    p.bump_as(SyntaxKind::TypeKw);
    if !p.eat(SyntaxKind::LowerIdent) {
        p.expect(SyntaxKind::UpperIdent);
    }
    items::generics(p);
    declaration.complete(p, SyntaxKind::BuiltInType);
}
