//! Handlers that tasks running at the same time can share (EFF-32, EFF-33).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{ExprId, LocalId};
use asterion_span::UnorderedSet;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::scopes::Performed;
use crate::code::effects::tasks::shared;
use crate::code::effects::tasks::shared::{Shared, Use};
use crate::code::effects::tasks::tree::Tree;
use crate::types::ty::Ty;

/// A `handle`, and the effects of the code that it handles.
pub(crate) struct HandledCode {
    pub(crate) id: ExprId,
    /// The effects of the handled code, with those that handlers inside it catch.
    pub(crate) performed: Vec<Performed>,
    /// Whether the `handle` handles `Async` itself, so that the code under it cannot start tasks
    /// (EFF-21).
    pub(crate) handles_async: bool,
}

impl Checker<'_, '_> {
    /// Reports clauses that tasks could run at the same time as other code that uses the same
    /// variable. Code with other mistakes is not looked at, because its effects are not known.
    // [EFF-33]
    pub(crate) fn check_tasks(&mut self) {
        let handlers = mem::take(&mut self.found.handlers);
        if self.error.is_some() || self.diagnostics.has_errors() {
            return;
        }
        let parallel: Vec<ExprId> = handlers
            .iter()
            .filter(|handled| !handled.handles_async && self.can_run_tasks(handled))
            .map(|handled| handled.id)
            .collect();
        if parallel.is_empty() {
            return;
        }
        let tree = Tree::new(self.body);
        let functions = self.function_locals();
        for handle in parallel {
            for shared in shared::shared(&tree, handle, &functions) {
                self.report_shared(shared, handle);
            }
        }
    }

    /// Whether the handled code can start tasks that run at the same time: its effects that pass
    /// the handlers inside it contain `Async`, or effects that are not known here (EFF-33).
    fn can_run_tasks(&self, handled: &HandledCode) -> bool {
        let Some(waiting) = self.context.async_effect() else {
            return false;
        };
        let is_async = |ty| matches!(self.unifier.get(ty), Ty::Effect(item, _) if *item == waiting);
        handled.performed.iter().any(|performed| {
            let effects = self.unifier.effects(performed.row);
            let is_caught = performed.caught.iter().any(|caught| is_async(*caught));
            let is_unknown = |ty| {
                matches!(
                    self.unifier.get(ty),
                    Ty::Param(_) | Ty::Associated(_) | Ty::Variable(_)
                )
            };
            let has_async = effects.known.iter().any(|effect| is_async(*effect));
            effects.rest.is_some()
                || effects.known.iter().any(|effect| is_unknown(*effect))
                || (has_async && !is_caught)
        })
    }

    /// The variables whose type is a function type.
    fn function_locals(&self) -> UnorderedSet<LocalId> {
        let mut functions = UnorderedSet::default();
        for (local, _) in self.body.locals.iter() {
            let Some(ty) = self.found.locals.get(&local) else {
                continue;
            };
            if let Ty::Function(_) = self.unifier.get(*ty) {
                functions.insert(local);
            }
        }
        functions
    }

    // [EFF-33]
    fn report_shared(&mut self, shared: Shared, handle: ExprId) {
        let variable = self.text(self.body.locals[shared.variable].name);
        let name = |local: LocalId| self.text(self.body.locals[local].name);
        let through = |at: Use| {
            if at.name == shared.variable {
                String::new()
            } else {
                format!(" through `{}`", name(at.name))
            }
        };
        let message = format!(
            "the code under this `handle` uses `{variable}`{}, and a clause of the `handle` uses \
             it{}; the code can run tasks, and the clause can run for one of them at the same \
             time",
            through(shared.in_handled),
            through(shared.in_clause),
        );
        let in_handled = self.place(self.node(shared.in_handled.at));
        let in_clause = self.place(self.node(shared.in_clause.at));
        let note = format!(
            "use `{variable}` after the `handle` or in its `return` clause, when the tasks have \
             ended; to read it earlier, give the effect an operation whose clause gives its value"
        );
        let report = Report::new(SpecRule::EFF_33, in_handled, message)
            .label(in_clause, "the clause uses it here")
            .label(self.place(self.node(handle)), "this `handle`")
            .note(note);
        self.report(report);
    }
}
