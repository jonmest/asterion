//! Parameters that nothing uses (ARC-21).

use asterion_diag::{Diagnostics, Fix, Location, Report};
use asterion_resolve::{Body, Expr, FunctionOwner, ItemKind};
use asterion_span::{ItemId, UnorderedSet};
use asterion_spec::SpecRule;

use crate::project::{Project, Resolved};

/// Warns about the parameters of functions at the top level of modules that their code never
/// uses. A function that the program uses as a value is left out, because the type that it is
/// used as asks for its parameters, and so are the functions of traits and implementations.
pub(crate) fn parameters(project: &Project<'_>, declarations: &[Resolved<'_>]) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    let values = used_as_values(declarations);
    let all = declarations.iter();
    let with_code = all.filter_map(|declaration| Some((declaration.item, declaration.body?)));
    for (item, body) in with_code {
        let is_function = project
            .item(item)
            .is_some_and(|found| found.kind == ItemKind::Function);
        let has_errors = project.file(item.file).syntax_error.is_some() || has_errors(body);
        if !is_function || has_errors || values.contains(&item) {
            continue;
        }
        let mut used = UnorderedSet::default();
        for (_, expr) in body.expressions.iter() {
            if let Expr::Local(local) = expr.content {
                used.insert(local);
            }
        }
        for parameter in &body.parameters {
            let local = body.locals[*parameter];
            let name = project.text(local.name);
            if used.contains(parameter) || name.starts_with('_') {
                continue;
            }
            let message = format!("`{name}` is never used; write `_{name}` if that is on purpose");
            let place = Location::node(item, local.node);
            let new = format!("_{name}");
            let fix = Fix::rename(place, name, new);
            diagnostics.warning(Report::new(SpecRule::ARC_21, place, message).fix(fix));
        }
    }
    diagnostics
}

/// The functions that code uses other than by calling them.
fn used_as_values(declarations: &[Resolved<'_>]) -> UnorderedSet<ItemId> {
    let mut values = UnorderedSet::default();
    let bodies = declarations
        .iter()
        .filter_map(|declaration| declaration.body);
    for body in bodies {
        let mut called = UnorderedSet::default();
        for (_, expr) in body.expressions.iter() {
            if let Expr::Call { function, .. } = expr.content {
                called.insert(function);
            }
        }
        for (id, expr) in body.expressions.iter() {
            if called.contains(&id) {
                continue;
            }
            if let Expr::Function(item) = expr.content {
                values.insert(item);
            }
            if let Expr::FunctionOf {
                of: FunctionOwner::Effect { function, .. },
                ..
            } = expr.content
            {
                values.insert(function);
            }
            // `Point.shifted` is the function `shifted` of the module of `Point`.
            if let Expr::FunctionOf {
                of: FunctionOwner::Declared(owner),
                name,
            } = expr.content
            {
                let earlier_duplicates = 0;
                let file = owner.file;
                values.insert(ItemId {
                    file,
                    name,
                    earlier_duplicates,
                });
            }
        }
    }
    values
}

/// Whether code could not be understood, so that a use may be missing.
fn has_errors(body: &Body) -> bool {
    let mut expressions = body.expressions.iter();
    expressions.any(|(_, expr)| matches!(expr.content, Expr::Error(_)))
}
