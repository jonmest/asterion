//! Variables that the clauses of a `handle` and the code that it handles both use (EFF-33).

use asterion_resolve::{Expr, ExprId, LocalId, Mutability};
use asterion_span::UnorderedSet;

use crate::code::effects::tasks::tree::{Source, Tree};

/// A variable that a clause uses, and that the handled code uses as well.
#[derive(Debug, Clone, Copy)]
pub(super) struct Shared {
    /// The `mut` variable from outside of the `handle`.
    pub(super) variable: LocalId,
    /// Where a clause uses it, and the name that it uses there.
    pub(super) in_clause: Use,
    /// Where the handled code uses it, and the name that it uses there.
    pub(super) in_handled: Use,
}

/// A name of a variable, or of a function value that may share it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Use {
    pub(super) name: LocalId,
    pub(super) at: ExprId,
}

/// The variables that the clauses of `handle` share with the code that it handles. `functions`
/// are the variables whose type is a function type.
pub(super) fn shared(
    tree: &Tree<'_>,
    handle: ExprId,
    functions: &UnorderedSet<LocalId>,
) -> Vec<Shared> {
    let Expr::Handle { value, clauses, .. } = &tree.body.expressions[handle].content else {
        return Vec::new();
    };
    let in_clauses: Vec<(LocalId, ExprId)> = clauses
        .iter()
        .flat_map(|clause| tree.uses(clause.value))
        .collect();
    let in_handled = tree.uses(*value);
    let mut shared = Vec::new();
    for (variable, local) in tree.body.locals.iter() {
        let is_outside = !tree.is_declared_in(variable, handle);
        if local.mutability != Mutability::Mutable || !is_outside {
            continue;
        }
        let sharing = sharing(tree, variable, handle, functions);
        let first = |uses: &[(LocalId, ExprId)]| {
            let mut found = uses.iter().filter(|(name, _)| sharing.contains(name));
            found.next().map(|(name, at)| Use {
                name: *name,
                at: *at,
            })
        };
        if let (Some(in_clause), Some(in_handled)) = (first(&in_clauses), first(&in_handled)) {
            shared.push(Shared {
                variable,
                in_clause,
                in_handled,
            });
        }
    }
    shared
}

/// `variable`, and the variables whose value may be a closure that shares it (MODE-20): those
/// whose value comes from code that names one of them, and the parameters of function type of
/// the closures and clauses around `handle` that are inside of the block of `variable`, as the
/// compiler cannot tell what is passed to them.
fn sharing(
    tree: &Tree<'_>,
    variable: LocalId,
    handle: ExprId,
    functions: &UnorderedSet<LocalId>,
) -> Vec<LocalId> {
    let mut sharing = vec![variable];
    let around = tree.around(handle);
    let mut given = Vec::new();
    for binding in &tree.bindings {
        if !functions.contains(&binding.local) {
            continue;
        }
        match binding.source {
            Source::Parameter => {
                let is_around = around.contains(&binding.owner);
                if is_around && !tree.is_declared_in(variable, binding.owner) {
                    sharing.push(binding.local);
                }
            }
            Source::Code(value) => {
                let names = tree.uses(value).into_iter().map(|(name, _)| name);
                given.push((binding.local, names.collect::<Vec<_>>()));
            }
            Source::Part => {}
        }
    }
    let mut is_growing = true;
    while is_growing {
        is_growing = false;
        for (local, names) in &given {
            if !sharing.contains(local) && names.iter().any(|name| sharing.contains(name)) {
                sharing.push(*local);
                is_growing = true;
            }
        }
    }
    sharing
}
