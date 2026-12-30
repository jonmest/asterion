//! Creating and updating records, which look like blocks at first.

use super::{SEMICOLON, expressions, statements};
use crate::SyntaxKind;
use crate::parser::{
    Base, Completed, Context, Marker, NameCase, Parser, RecordItem, Spacing, WrongUpdate,
};

/// Reads `{ id, total: 5 }` after the name of a record.
pub(super) fn fields(p: &mut Parser<'_>) {
    let fields = p.start();
    p.bump();
    let items = rest_of_items(p, Vec::new());
    if items.iter().any(|item| item.base().is_some()) {
        p.report_update(WrongUpdate::Named, &items);
    }
    fields.complete(p, SyntaxKind::RecordExprFields);
}

/// Reads the items after the first ones, and the closing brace.
fn rest_of_items(p: &mut Parser<'_>, mut items: Vec<RecordItem>) -> Vec<RecordItem> {
    p.list(SyntaxKind::RBrace, |p| {
        items.push(if p.at(SyntaxKind::DotDot) {
            RecordItem::Base(base(p))
        } else {
            let start = p.position();
            field(p);
            RecordItem::Field(p.part_from(start))
        });
    });
    items
}

/// Reads `..order`. A third dot is read as well, and reported with the whole record.
fn base(p: &mut Parser<'_>) -> Base {
    let rest = p.start();
    let mark = p.position();
    p.bump();
    let has_third_dot = p.at(SyntaxKind::Dot) && p.spacing(0) == Spacing::Joined;
    if has_third_dot {
        p.bump();
    }
    let start = p.position();
    expressions::expr(p);
    let record = p.part_from(start);
    rest.complete(p, SyntaxKind::RestExpr);
    Base {
        mark,
        record,
        has_third_dot,
    }
}

/// Reads `total: 5`, or `total` for `total: total`.
fn field(p: &mut Parser<'_>) {
    let field = p.start();
    let has_name = if p.current().is_keyword_token() {
        p.keyword_name(NameCase::Lower)
    } else {
        p.expect(SyntaxKind::LowerIdent)
    };
    if !has_name {
        return;
    }
    if p.eat(SyntaxKind::Colon) {
        expressions::expr(p);
    }
    field.complete(p, SyntaxKind::RecordExprField);
}

/// Reads `{ a(); b() }` or `{ ..order, total: 5 }`. The dots say which one it is.
pub(super) fn block_or_update(p: &mut Parser<'_>) -> Completed {
    let braces = p.start();
    let has_fields = p.nth(1) == SyntaxKind::LowerIdent && p.nth(2) == SyntaxKind::Colon;
    if has_fields || p.nth(1) == SyntaxKind::DotDot {
        return update(p, braces);
    }
    p.bump();
    let is_statement = p.at(SyntaxKind::LetKw)
        || p.at(SyntaxKind::DeferKw)
        || p.at(SyntaxKind::WithKw)
        || p.at(SyntaxKind::RBrace)
        || p.at_declaration();
    if !is_statement && let Some(base) = base_before_with(p) {
        // The code of this repository still has this form, so it is not reported.
        rest_of_items(p, vec![RecordItem::Base(base)]);
        return braces.complete(p, SyntaxKind::UpdateExpr);
    }
    statements::rest_of_block(p);
    braces.complete(p, SyntaxKind::Block)
}

/// Reads `{ ..order, total: 5 }` (EXP-23), or fields without the name of a type before them.
fn update(p: &mut Parser<'_>, braces: Marker) -> Completed {
    let start = p.position();
    p.bump();
    let items = rest_of_items(p, Vec::new());
    let bases: Vec<_> = items.iter().filter_map(RecordItem::base).collect();
    let Some(base) = bases.first() else {
        p.report_record_without_name(start);
        return braces.complete(p, SyntaxKind::Error);
    };
    if items.first().is_some_and(|first| first.base().is_none()) {
        p.report_update(WrongUpdate::Late, &items);
    } else if bases.len() > 1 {
        p.report_update(WrongUpdate::Two, &items);
    } else if items.len() == 1 {
        p.report_no_changes(start, *base);
    } else if base.has_third_dot {
        p.report_update(WrongUpdate::ThreeDots, &items);
    }
    braces.complete(p, SyntaxKind::UpdateExpr)
}

/// Reads the first expression after a `{`. If `with` follows, it is the base of an update in
/// another form, and the `with` is read as well. Otherwise it was the first statement of a block.
fn base_before_with(p: &mut Parser<'_>) -> Option<Base> {
    let start = p.position();
    p.within(Context::BLOCK, |p| {
        let body = statements::body(p);
        if let Some(statements::Body::Value(value)) = body {
            if p.continues_with(SyntaxKind::WithKw) {
                let record = p.part_from(start);
                value.precede(p).complete(p, SyntaxKind::RestExpr);
                let mark = p.position();
                p.bump();
                return Some(Base {
                    mark,
                    record,
                    has_third_dot: false,
                });
            }
            value.precede(p).complete(p, SyntaxKind::ExprStmt);
        }
        if body.is_some() {
            p.separator(SEMICOLON, SyntaxKind::RBrace);
        }
        None
    })
}
