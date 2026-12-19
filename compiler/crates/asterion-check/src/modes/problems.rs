//! The reports about `local` values that would be kept.

use asterion_diag::{Location, Report};
use asterion_resolve::{Expr, ExprId, LocalId, SignatureKind, TypeRef};
use asterion_span::UnorderedSet;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::modes::values;
use crate::modes::values::{Limit, Problem, Reason, Use};
use crate::types::modes;
use crate::types::ty::Ty;

impl Checker<'_, '_> {
    /// Reports where a `local` value would be kept. Code with other mistakes is not looked at,
    /// because it is not known what its calls do with their arguments.
    pub(crate) fn check_modes(&mut self) {
        if self.error.is_some() || self.diagnostics.has_errors() {
            return;
        }
        let copied = self.copied_locals();
        let built_in_loops = self.built_in_loops();
        let problems = values::problems(self.body, &self.found.passed, &copied, &built_in_loops);
        for problem in problems {
            let report = self.kept(problem);
            self.report(report);
        }
    }

    /// The variables whose values are copied, so `local` says nothing about them (MODE-05).
    fn copied_locals(&self) -> UnorderedSet<LocalId> {
        let mut copied = UnorderedSet::default();
        for (local, _) in self.body.locals.iter() {
            let Some(ty) = self.found.locals.get(&local) else {
                continue;
            };
            if modes::is_copied(self.unifier.get(*ty)) {
                copied.insert(local);
            }
        }
        copied
    }

    /// The expressions of `for` whose items have a built-in collection type.
    fn built_in_loops(&self) -> UnorderedSet<ExprId> {
        let mut loops = UnorderedSet::default();
        for (_, expression) in self.body.expressions.iter() {
            let Expr::For { items, .. } = &expression.content else {
                continue;
            };
            let Some(ty) = self.found.type_of(*items) else {
                continue;
            };
            if self.is_built_in_iterable(self.unifier.get(ty)) {
                loops.insert(*items);
            }
        }
        loops
    }

    /// Whether a type is one of the collections that the library gives `Iter`.
    fn is_built_in_iterable(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Array(_) => true,
            Ty::Named(item, _) => {
                let list = self.context.list().map(|list| list.item);
                let range = self.context.prelude_type("Range");
                let map = self.context.module_type("std/map", "Map");
                let set = self.context.module_type("std/set", "Set");
                [list, range, map, set]
                    .into_iter()
                    .flatten()
                    .any(|found| found == *item)
            }
            Ty::Error(_)
            | Ty::Primitive(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Variable(_) => false,
        }
    }

    fn variable_name(&self, local: LocalId) -> String {
        self.text(self.body.locals[local].name)
    }

    fn kept(&self, Problem { limit, how }: Problem) -> Report {
        let name = self.variable_name(limit.variable);
        let closure = if self.is_block_at(limit.node) {
            "the block after the call"
        } else {
            "this closure"
        };
        let what = match limit.reason {
            Reason::Parameter => format!("`{name}` is `local`"),
            Reason::Uses => format!("{closure} uses `{name}`, which is `local`"),
            Reason::Shares => format!("{closure} shares the variable `{name}`"),
            Reason::Element => format!("`{name}` is `local` because the collection is"),
        };
        let consequence = match how {
            Use::Returned => "it cannot be returned".to_owned(),
            Use::Stored => "it cannot be put into another value".to_owned(),
            Use::Passed => "it cannot be passed to a parameter that may keep it".to_owned(),
            Use::Task => "it cannot run as a task".to_owned(),
            Use::Ordinary => "it cannot be used where any value can be kept".to_owned(),
            Use::Resumed => "it cannot be given to `resume`".to_owned(),
            Use::Assigned(variable) => {
                let variable = self.variable_name(variable);
                format!("it cannot be put into `{variable}`, which holds values that may be kept")
            }
            Use::Outlived(variable) => {
                let variable = self.variable_name(variable);
                format!("it cannot be put into `{variable}`, which can be used for longer")
            }
            Use::Circle(variable) => {
                let variable = self.variable_name(variable);
                format!(
                    "it cannot be put into `{variable}`, which can change: a closure cannot \
                     refer to itself, also not through another one"
                )
            }
            Use::Leaves if limit.reason == Reason::Shares => {
                format!("it cannot leave the block of `{name}`")
            }
            Use::Leaves => "it cannot leave the code that it was passed to".to_owned(),
            Use::AfterResume => {
                "it cannot be used after `resume`, when the code that passed it has gone on"
                    .to_owned()
            }
        };
        let rule = match (limit.reason, how) {
            (_, Use::Task) => SpecRule::EFF_31,
            (_, Use::Circle(_)) => SpecRule::MODE_30,
            (Reason::Shares, _) => SpecRule::MODE_20,
            (_, Use::Leaves | Use::Outlived(_) | Use::AfterResume) => SpecRule::MODE_04,
            (Reason::Parameter | Reason::Uses | Reason::Element, _) => SpecRule::MODE_05,
        };
        let place = Location::node(self.item, limit.node);
        let report = Report::new(rule, place, format!("{what}, so {consequence}"));
        match self.advice_to_keep(limit) {
            Some(advice) => report.note(advice),
            None => report,
        }
    }

    fn advice_to_keep(&self, limit: Limit) -> Option<String> {
        let name = self.variable_name(limit.variable);
        if limit.reason == Reason::Shares {
            let advice = format!(
                "to use the value that `{name}` has now, copy it first, as in `let now = {name}`"
            );
            return Some(advice);
        }
        let ty = self.found.locals.get(&limit.variable)?;
        // The parameter of a closure or of a clause has its type from somewhere else.
        let mut own = self.body.parameters.iter();
        let position = own.position(|parameter| *parameter == limit.variable)?;
        let SignatureKind::Function(function) = &self.signature.kind else {
            return None;
        };
        // `kept` can be written only where the type of a function is written without a mode.
        let written = function.parameters.get(position)?.ty;
        let has_mode = matches!(
            self.signature.types[written].content,
            TypeRef::WithModes(..) | TypeRef::Own(_)
        );
        if has_mode || !matches!(self.unifier.get(*ty), Ty::Function(_)) {
            return None;
        }
        let advice = format!(
            "a function that is passed is `local`; write `kept` before the type of `{name}` to \
             keep it"
        );
        Some(advice)
    }
}
