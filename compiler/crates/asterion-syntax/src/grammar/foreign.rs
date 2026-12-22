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
        signature(p);
        p.separator(SEMICOLON_OR_COMMA, SyntaxKind::RBrace);
    });
    item.complete(p, SyntaxKind::Extern);
}

/// A function of an `extern` block, which MAY have a visibility.
fn signature(p: &mut Parser<'_>) {
    if !p.at_keyword(SyntaxKind::PubKw) {
        return items::signature(p);
    }
    let function = p.start();
    items::visibility(p);
    if p.at(SyntaxKind::FnKw) {
        items::function(p, function, Body::Forbidden);
    } else {
        p.expected("`fn`");
        function.complete(p, SyntaxKind::Error);
    }
}
