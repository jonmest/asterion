//! Type and effect hints that were not written in the code.

use asterion_check::{Ty, TyId, Types};
use asterion_resolve::{Body, Expr};
use asterion_span::Anchor;
use asterion_syntax::SyntaxNode;
use asterion_syntax::ast::{self, AstNode, Item};

use crate::project::editor::inlay::handled;
use crate::project::editor::{Inlay, InlayKind};
use crate::project::index::{Declared, Spot};

/// The type of a `let` without one written, the effects of a function without `does`, and what each
/// `with` handles.
pub(crate) fn hints(declared: &Declared<'_>, body: Option<&Body>, entries: &[Spot]) -> Vec<Inlay> {
    let Some(declaration) = declared
        .file
        .declarations()
        .iter()
        .find(|declaration| declaration.id == declared.item)
    else {
        return Vec::new();
    };
    let mut hints = Vec::new();
    if let (Item::Fn(function), Some(body)) = (&declaration.syntax, body)
        && let Some(hint) = effect_hint(declared, function, body)
    {
        hints.push(hint);
    }
    if let Some(body) = body
        && let Some(checked) = declared.checked
    {
        for node in declaration.syntax.syntax().descendants() {
            let Some(statement) = ast::LetStmt::cast(node) else {
                continue;
            };
            if let Some(hint) = type_hint(&statement, entries) {
                hints.push(hint);
            }
        }
        hints.extend(closure_hints(declared, declaration.syntax.syntax(), body));
        hints.extend(handled::hints(declared, checked, body));
    }
    hints.sort_by_key(|hint| hint.offset);
    hints
}

/// The inferred type of a `let` statement without a written type.
fn type_hint(statement: &ast::LetStmt, entries: &[Spot]) -> Option<Inlay> {
    if statement.annotation().is_some() {
        return None;
    }
    let pattern = statement.pattern()?;
    if matches!(pattern, ast::Pattern::WildcardPat(_)) {
        return None;
    }
    let range = pattern.syntax().text_range();
    let spot = entries
        .iter()
        .find(|spot| spot.range == range && spot.ty.as_ref().is_some_and(|ty| !ty.is_empty()))?;
    let ty = spot.ty.as_deref()?;
    Some(Inlay {
        offset: range.end(),
        label: format!(": {ty}"),
        kind: InlayKind::Type,
    })
}

/// The inferred effects of a function without `does`.
fn effect_hint(declared: &Declared<'_>, function: &ast::Fn, body: &Body) -> Option<Inlay> {
    if function.effects().is_some() {
        return None;
    }
    let checked = declared.checked?;
    let own = checked.row.map(|row| render_row(declared, checked, row));
    let text = match own {
        Some(text) if !is_empty(&text) => text,
        _ => body_effects(declared, checked, body)?,
    };
    let end = function
        .return_type()
        .map(|ty| ty.syntax().text_range().end())
        .or_else(|| {
            function
                .params()
                .map(|params| params.syntax().text_range().end())
        })
        .unwrap_or_else(|| function.syntax().text_range().end());
    Some(Inlay {
        offset: end,
        label: format!("does {text}"),
        kind: InlayKind::Effects,
    })
}

/// The effects that the body has, without those that a `handle` or the `Result` of a call catches.
fn body_effects(
    declared: &Declared<'_>,
    checked: &asterion_check::Checked,
    body: &Body,
) -> Option<String> {
    let mut excluded = Vec::new();
    for (id, expression) in body.expressions.iter() {
        if let Expr::Handle { .. } = &expression.content
            && let Some(types) = checked.handled.get(&id)
        {
            excluded.extend(types.iter().copied());
        }
    }
    let mut texts = Vec::new();
    for (id, _) in body.expressions.iter() {
        let Some(row) = checked.effects.get(&id) else {
            continue;
        };
        let mut effects = Vec::new();
        row_effects(&checked.types, *row, &mut effects);
        for effect in effects {
            if excluded.contains(&effect) {
                continue;
            }
            let text = asterion_check::type_text(
                declared.context,
                &declared.signature.generics,
                &checked.types,
                effect,
            );
            if !text.is_empty() && !texts.contains(&text) {
                texts.push(text);
            }
        }
    }
    texts.sort();
    join_effects(&texts)
}

/// The effects of a row, each once.
fn row_effects(types: &Types, ty: TyId, found: &mut Vec<TyId>) {
    match types.get(ty) {
        Ty::Row(row) => {
            for effect in &row.effects {
                row_effects(types, *effect, found);
            }
        }
        Ty::Effect(..) | Ty::Param(_) => found.push(ty),
        Ty::Error(_)
        | Ty::Primitive(_)
        | Ty::Array(_)
        | Ty::Named(..)
        | Ty::Associated(_)
        | Ty::Tuple(_)
        | Ty::Function(_)
        | Ty::Shared(_)
        | Ty::Variable(_) => {}
    }
}

/// The effects of closures whose row is inferred from where they are used.
fn closure_hints(declared: &Declared<'_>, root: &SyntaxNode, body: &Body) -> Vec<Inlay> {
    let Some(checked) = declared.checked else {
        return Vec::new();
    };
    let mut hints = Vec::new();
    for (id, expression) in body.expressions.iter() {
        let Expr::Closure(closure) = &expression.content else {
            continue;
        };
        if closure.effects.is_some() {
            continue;
        }
        let Some(ty) = checked.expressions.get(&id).copied() else {
            continue;
        };
        let Ty::Function(function) = checked.types.get(ty) else {
            continue;
        };
        let text = render_row(declared, checked, function.row);
        if is_empty(&text) {
            continue;
        }
        let anchor = Anchor {
            item: declared.item,
            node: expression.node,
        };
        let Some(range) = declared.file.parsed.find(anchor) else {
            continue;
        };
        let Some(node) = root
            .descendants()
            .filter_map(ast::ClosureExpr::cast)
            .find(|node| node.syntax().text_range().start() == range.start())
        else {
            continue;
        };
        let params = node.params().map(|params| params.syntax().text_range());
        let result = node.return_type().map(|ty| ty.syntax().text_range());
        let offset = result.or(params).unwrap_or(range).end();
        hints.push(Inlay {
            offset,
            label: format!("does {text}"),
            kind: InlayKind::Effects,
        });
    }
    hints
}

/// The text of a row of effects.
fn render_row(declared: &Declared<'_>, checked: &asterion_check::Checked, row: TyId) -> String {
    asterion_check::type_text(
        declared.context,
        &declared.signature.generics,
        &checked.types,
        row,
    )
}

/// Whether the text of effects names none.
fn is_empty(text: &str) -> bool {
    text.is_empty() || text == "()" || text == "_"
}

/// Effects as a row, with parentheses when there are several.
fn join_effects(texts: &[String]) -> Option<String> {
    match texts {
        [] => None,
        [only] => Some(only.clone()),
        _ => Some(format!("({})", texts.join(", "))),
    }
}
