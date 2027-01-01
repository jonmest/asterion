//! The reports about `local` values that would be kept.

use asterion_diag::{Location, Report};
use asterion_resolve::{ClosureForm, Expr, ExprId, LocalId, SignatureKind, TypeRef};
use asterion_span::{NodeId, UnorderedMap, UnorderedSet};
use asterion_spec::SpecRule;
use asterion_spec::library::names;

use crate::checker::Checker;
use crate::modes::values;
use crate::modes::values::{Elements, Limit, Problem, Reason, Use};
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
        let loops = self.loops();
        let problems = values::problems(self.body, &self.found.passed, &copied, &loops);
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

    /// The items of each `for` that asks `Iter`, and what their elements are if they are `local`.
    fn loops(&self) -> UnorderedMap<ExprId, Elements> {
        let mut loops = UnorderedMap::default();
        for (_, expression) in self.body.expressions.iter() {
            let Expr::For { items, .. } = &expression.content else {
                continue;
            };
            let Some(ty) = self.found.type_of(*items) else {
                continue;
            };
            if self.is_built_in_iterable(self.unifier.get(ty)) {
                loops.insert(*items, Elements::Local);
            } else if self.source_of(ty).is_none() {
                loops.insert(*items, Elements::Ordinary);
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
                let in_modules = [
                    names::QUEUE,
                    names::MAP,
                    names::SET,
                    names::SORTED_MAP,
                    names::SORTED_SET,
                ];
                let in_modules = in_modules.map(|name| self.context.module_type(name));
                [list, range]
                    .into_iter()
                    .chain(in_modules)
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
            | Ty::Shared(_)
            | Ty::Variable(_) => false,
        }
    }

    fn variable_name(&self, local: LocalId) -> String {
        self.local_text(local)
    }

    /// The report about the closure at `node`, which shares `variable`, where it would be kept as `how`
    /// says.
    pub(crate) fn kept_closure(&self, node: NodeId, variable: LocalId, how: Use) -> Report {
        let limit = Limit::of_closure(node, variable);
        self.kept(Problem { limit, how })
    }

    fn kept(&self, Problem { limit, how }: Problem) -> Report {
        let name = self.variable_name(limit.variable);
        let closure = match self.block_form_at(limit.node) {
            Some(ClosureForm::BlockAfterCall) => "the block after the call",
            Some(ClosureForm::With) => "the code after `with`",
            Some(ClosureForm::Fn | ClosureForm::Gap) | None => "this closure",
        };
        let what = match limit.reason {
            Reason::Parameter => format!("`{name}` is `local`"),
            Reason::Uses => format!("{closure} uses `{name}`, which is `local`"),
            Reason::Shares => format!("{closure} uses the variable `{name}`, which can change"),
            Reason::Element => format!("`{name}` is `local` because the collection is"),
        };
        let consequence = match how {
            Use::Returned => "it cannot be returned".to_owned(),
            Use::Stored => "it cannot be put into another value".to_owned(),
            Use::Passed => "it cannot be passed to a parameter that may keep it".to_owned(),
            Use::Task => "it cannot run as a task".to_owned(),
            Use::Ordinary => "it cannot be used here, where it could be kept".to_owned(),
            Use::Resumed => "it cannot be given to `resume`".to_owned(),
            Use::Answered => "it cannot be the answer of an operation".to_owned(),
            Use::Assigned(variable) => {
                let variable = self.variable_name(variable);
                format!("it cannot be put into `{variable}`, whose values may be kept")
            }
            Use::Outlived(variable) => {
                let variable = self.variable_name(variable);
                format!(
                    "it cannot be put into `{variable}`, which can still be used later, when it is \
                     not valid any more"
                )
            }
            Use::Circle(variable) => {
                let variable = self.variable_name(variable);
                format!(
                    "it cannot be put into `{variable}`, which can change: a closure cannot \
                     refer to itself, also not through another one"
                )
            }
            Use::Leaves if limit.reason == Reason::Shares => {
                format!("it cannot be used outside of the block that declares `{name}`")
            }
            Use::Leaves => "it cannot be used outside of the code that it was passed to".to_owned(),
            Use::AfterResume => {
                "it cannot be used after `resume`: do what needs it before `resume`".to_owned()
            }
        };
        let rule = match (limit.reason, how) {
            (_, Use::Task) => SpecRule::EFF_31,
            (_, Use::Circle(_)) => SpecRule::MODE_30,
            (Reason::Shares, _) => SpecRule::MODE_20,
            (_, Use::Leaves | Use::Outlived(_) | Use::AfterResume) => SpecRule::MODE_04,
            (Reason::Parameter | Reason::Uses | Reason::Element, _) => SpecRule::MODE_05,
        };
        self.report_kept(rule, limit, format!("{what}, so {consequence}"))
    }

    /// The report, with a note on why the value is `local` or how to keep it.
    fn report_kept(&self, rule: SpecRule, limit: Limit, message: String) -> Report {
        let mode_of_trait = self.mode_of_trait(limit);
        // The rule that gives the parameter its mode says why (MODE-17).
        let rule = if mode_of_trait.is_some() && rule == SpecRule::MODE_05 {
            SpecRule::MODE_17
        } else {
            rule
        };
        let report = Report::new(rule, Location::node(self.item, limit.node), message);
        let report = match mode_of_trait.or_else(|| self.advice_to_keep(limit)) {
            Some(advice) => report.note(advice),
            None => report,
        };
        if rule == SpecRule::EFF_31 && limit.reason == Reason::Shares {
            return report.note(
                "give what the task found as its result; for a value that several tasks change, \
                 write a `handle` around their scope",
            );
        }
        report
    }

    /// Why a parameter of a function of an implementation is `local` without the word (MODE-17).
    fn mode_of_trait(&self, limit: Limit) -> Option<String> {
        let is_parameter = matches!(limit.reason, Reason::Parameter | Reason::Uses);
        if !is_parameter || !self.found.passed.from_trait.contains(&limit.variable) {
            return None;
        }
        let around = self
            .context
            .implementation(self.signature.enclosing?.item)?;
        let name = self.text(around.implementation.of.ok()?.name);
        let note = format!(
            "the trait `{name}` promises not to keep this argument (`local`), so this function may \
             not keep it either"
        );
        Some(note)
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
