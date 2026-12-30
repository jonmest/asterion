//! Imports (section 2).

use asterion_spec::SpecRule;

use crate::SyntaxKind;
use crate::parser::{Marker, NameCase, Parser, Part, WrittenImport};

const LIST: &str = "list the names to import, as in `(Order, confirm)`";

/// Reads `import domain/order (Order, confirm) as ord`. The visibility was read if there is one, as
/// in `pub import yaml/parser (parse)`.
pub(super) fn import(p: &mut Parser<'_>, import: Marker) {
    if p.has_declarations() {
        p.error(SpecRule::MOD_07, "imports go before all declarations");
    }
    p.bump_as(SyntaxKind::ImportKw);
    p.report_names_before_module();
    let start = p.position();
    p.expect(SyntaxKind::LowerIdent);
    while p.eat(SyntaxKind::Slash) {
        p.expect(SyntaxKind::LowerIdent);
    }
    let module = p.part_from(start);
    let has_names = p.continues_with(SyntaxKind::LParen);
    if has_names {
        names(p);
    }
    let alias = alias(p);
    if !has_names {
        names_in_another_form(p, WrittenImport { module, alias });
    }
    import.complete(p, SyntaxKind::Import);
}

/// Reads `as ord`, and returns the name.
fn alias(p: &mut Parser<'_>) -> Option<Part> {
    if !p.at_word("as") || p.at_new_statement() {
        return None;
    }
    p.bump();
    let start = p.position();
    p.expect(SyntaxKind::LowerIdent);
    Some(p.part_from(start))
}

/// Reads `(Order, confirm)`.
fn names(p: &mut Parser<'_>) {
    let list = p.start();
    p.bump();
    if p.at(SyntaxKind::Star) {
        p.error(SpecRule::MOD_09, LIST);
    } else if p.at(SyntaxKind::RParen) {
        p.error(
            SpecRule::MOD_08,
            "leave out `()` if no name is imported with the module",
        );
    }
    p.list(SyntaxKind::RParen, |p| {
        name(p);
    });
    list.complete(p, SyntaxKind::ImportList);
}

/// Reads one name. Returns whether there was one.
fn name(p: &mut Parser<'_>) -> bool {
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
    is_name
}

/// Reads `Order, confirm` up to its end, or a `*`, which is reported.
fn names_or_star(p: &mut Parser<'_>) -> Vec<Part> {
    let mut names = Vec::new();
    if p.at(SyntaxKind::Star) {
        p.error(SpecRule::MOD_09, LIST);
        p.skip_token();
        return names;
    }
    loop {
        let start = p.position();
        if !name(p) {
            return names;
        }
        names.push(p.part_from(start));
        if !p.eat_on_line(SyntaxKind::Comma) {
            return names;
        }
    }
}

/// Reads names that are not in parentheses directly after the module: those after `with`, a dot, or
/// `as ord`, and those in braces. Reports them with the import as it is written here.
fn names_in_another_form(p: &mut Parser<'_>, import: WrittenImport) {
    let start = p.position();
    let is_other = p.at(SyntaxKind::WithKw)
        || p.at(SyntaxKind::Dot)
        || p.continues_with(SyntaxKind::LBrace)
        || p.continues_with(SyntaxKind::LParen);
    if !is_other || import.module.start == import.module.end {
        return;
    }
    let is_before = p.at(SyntaxKind::WithKw);
    if !p.eat(SyntaxKind::Dot) {
        p.eat(SyntaxKind::WithKw);
    }
    let list = p.start();
    let has_bracket = p.eat(SyntaxKind::LBrace) || p.eat(SyntaxKind::LParen);
    let names = names_or_star(p);
    if has_bracket && !p.eat(SyntaxKind::RBrace) {
        p.eat(SyntaxKind::RParen);
    }
    list.complete(p, SyntaxKind::ImportList);
    // The code of this repository still has this form.
    if !is_before || has_bracket {
        p.report_names_of_import(import, start, &names);
    }
}
