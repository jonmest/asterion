//! `Mutate`, the effect of a closure that shares a variable which changes (EFF-59).
//!
//! It is noted for each variable, as `Ty::Shared`. It goes from the closure to what calls it like any
//! other effect, and ends at the function or closure in which the variable is declared: a `local` value
//! never leaves the block of what it shares (MODE-20), so nobody outside can see the change.

use asterion_diag::Report;
use asterion_resolve::{Expr, ExprId, LocalId};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::closures::shared::{How, Shared};
use crate::code::effects::scopes::{Limit, Need, Performed, Which};
use crate::modes::values::Use;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Row, Ty, TyId};
use crate::types::unify::Comparison;

/// A function value that shares a variable, for a message.
struct SharingValue<'text> {
    subject: &'text str,
    variable: LocalId,
    /// Where it changes or reads the variable, or where it is used if that is not known.
    node: NodeId,
    /// Why it has its type.
    because: Option<Because>,
    /// The effects that it can have.
    allowed: TyId,
}

impl Checker<'_, '_> {
    /// Adds what the code of the closure `id` shares itself to its effects. The scope of its code is
    /// the innermost one.
    pub(super) fn share(&mut self, id: ExprId) {
        let shared = self.sharing.as_ref().map(|sharing| sharing.shared_by(id));
        for shared in shared.into_iter().flatten() {
            self.shares.all.push(shared);
            let effect = self.unifier.types.add(Ty::Shared(shared.variable));
            let row = Row::sorted(vec![effect]);
            let row = self.unifier.types.add(Ty::Row(row));
            self.pass_on(Performed {
                row,
                caught: Vec::new(),
                name: None,
                operation: None,
                node: shared.node,
                call: None,
            });
        }
    }

    /// The effects of `need` that do not go to the code around it: those of variables that end there,
    /// and those that are not asked for.
    pub(crate) fn left_out(&self, need: &Need) -> Vec<TyId> {
        let known = self.unifier.effects(need.performed.row).known;
        let left_out = known.into_iter().filter(|effect| {
            let Ty::Shared(variable) = *self.unifier.get(*effect) else {
                return need.which == Which::Shared;
            };
            need.which == Which::Written || self.ends_at(variable, need)
        });
        left_out.collect()
    }

    /// The variables whose effects are in a row.
    pub(crate) fn shared_in(&self, row: TyId) -> Vec<LocalId> {
        let known = self.unifier.effects(row).known.into_iter();
        let mut shared = Vec::new();
        for effect in known {
            if let Ty::Shared(variable) = *self.unifier.get(effect) {
                shared.push(variable);
            }
        }
        shared
    }

    /// Why a closure with these effects has another type than one that shares no variable, for a message
    /// that shows both.
    pub(crate) fn why_another_type(&self, row: TyId) -> Option<String> {
        let name = self.local_text(*self.shared_in(row).first()?);
        Some(format!(
            "this closure uses the variable `{name}`, which changes, so it cannot be passed where \
             a function without effects is needed"
        ))
    }

    /// Whether a variable is declared in the function or closure to which the effects of `need` go.
    fn ends_at(&self, variable: LocalId, need: &Need) -> bool {
        match need.limit {
            Limit::Signature | Limit::Main | Limit::Constant | Limit::Guard | Limit::Test => true,
            Limit::Closure | Limit::BlockAfterCall | Limit::With | Limit::Value => {
                let sharing = need.closure.zip(self.sharing.as_ref());
                sharing.is_some_and(|(closure, sharing)| sharing.ends_in(variable, closure))
            }
        }
    }

    /// The effects of `row`, and those that `more` stands for.
    pub(super) fn with_more(&mut self, row: TyId, more: TyId) -> TyId {
        let known = self.unifier.effects(row);
        if known.rest.is_some() || known.error.is_some() {
            return row;
        }
        let row = Row {
            rest: Some(more),
            ..Row::sorted(known.known)
        };
        self.unifier.types.add(Ty::Row(row))
    }

    /// Reports code of a closure that shares `variable`, where the closure can have no such effect.
    pub(crate) fn report_sharing(&mut self, effect: TyId, variable: LocalId, need: &Need) {
        let because = need.closure;
        let because = because.and_then(|closure| self.shares.because.get(&closure).copied());
        if let Some((closure, because)) = need.closure.zip(because)
            && let Some(how) = self.keeps(because, closure, variable)
        {
            let report = self.kept_closure(self.node(closure), variable, how);
            self.report(report);
            return;
        }
        let source = self.source(&need.performed, effect);
        let subject = match (need.performed.name, need.limit) {
            (Some(name), _) => format!("`{}`", self.text(name)),
            (None, Limit::BlockAfterCall) => "the block after the call".to_owned(),
            (None, Limit::With) => "the code after `with`".to_owned(),
            (None, Limit::Value) => "this function".to_owned(),
            (
                None,
                Limit::Closure
                | Limit::Signature
                | Limit::Main
                | Limit::Constant
                | Limit::Guard
                | Limit::Test,
            ) => "this closure".to_owned(),
        };
        let report = self.sharing_report(&SharingValue {
            subject: &subject,
            variable,
            node: source.node,
            because,
            allowed: need.to,
        });
        let through = need.performed.node;
        self.report(if source.node == through {
            report
        } else {
            report.label(self.place(through), "this call runs it")
        });
    }

    /// The report about a function value that shares a variable, where its type may not have that
    /// effect. `None` if the two types do not fit for another reason.
    pub(crate) fn shares_too_much(
        &mut self,
        found: TyId,
        want: Want,
        node: NodeId,
    ) -> Option<Report> {
        let (Ty::Function(function), Ty::Function(wanted)) =
            (self.unifier.get(found), self.unifier.get(want.ty))
        else {
            return None;
        };
        let (own, allowed) = (function.row, wanted.row);
        let (effect, variable) = self.only_shares(own, allowed)?;
        let body = self.body;
        let mut expressions = body.expressions.iter();
        let value = expressions.find(|(_, expression)| expression.node == node);
        if let Some((id, _)) = value
            && let Some(how) = self.keeps(want.because, id, variable)
        {
            return Some(self.kept_closure(node, variable, how));
        }
        let subject = match value.map(|(_, expression)| &expression.content) {
            Some(Expr::Local(local)) => format!("`{}`", self.local_text(*local)),
            Some(_) | None => "this function".to_owned(),
        };
        let source = value.and_then(|(id, _)| self.performed_by(id, effect));
        let source = source.map_or(node, |source| self.source(&source, effect).node);
        let report = self.sharing_report(&SharingValue {
            subject: &subject,
            variable,
            node: source,
            because: Some(want.because),
            allowed,
        });
        Some(if source == node {
            report
        } else {
            report.label(self.place(node), "it is passed here")
        })
    }

    /// The first effect in `own` of a variable, and the variable, if `allowed` has all other effects.
    fn only_shares(&mut self, own: TyId, allowed: TyId) -> Option<(TyId, LocalId)> {
        let allowed = self.unifier.effects(allowed);
        if allowed.rest.is_some() || allowed.error.is_some() {
            return None;
        }
        let mut shared = None;
        for effect in self.unifier.effects(own).known {
            if let Ty::Shared(variable) = *self.unifier.get(effect) {
                shared = shared.or(Some((effect, variable)));
                continue;
            }
            let mut fits =
                |other: &TyId| self.unifier.compare(effect, *other) != Comparison::Different;
            if !allowed.known.iter().any(&mut fits) {
                return None;
            }
        }
        shared
    }

    /// How the code around the function value `id` keeps it, which no function value that shares
    /// `variable` allows, whatever its effects are (MODE-20). `None` if it is only used.
    fn keeps(&self, because: Because, id: ExprId, variable: LocalId) -> Option<Use> {
        match because {
            Because::Argument { .. } => {
                let is_kept = self.found.passed.kept.contains(&id);
                is_kept.then_some(Use::Passed)
            }
            Because::Result(_) if self.body.parameters.contains(&variable) => Some(Use::Returned),
            Because::Result(_) => Some(Use::Leaves),
            Because::Field(_) | Because::Element(_) | Because::Rest => Some(Use::Stored),
            Because::Assigned(place) => Some(self.assigned_to(place)),
            Because::ClosureResult(_)
            | Because::Annotation(_)
            | Because::Test
            | Because::ClosureParameter
            | Because::Condition
            | Because::Logic
            | Because::Branch(_)
            | Because::Left(_)
            | Because::Position
            | Because::NoElse
            | Because::Statement
            | Because::Answer(_)
            | Because::Handled
            | Because::Stopped(_)
            | Because::Deferred
            | Because::Loop
            | Because::For
            | Because::Item(_) => None,
        }
    }

    /// How an assignment to `place` keeps a closure that shares a variable (MODE-30).
    fn assigned_to(&self, place: ExprId) -> Use {
        let Expr::Local(to) = self.body.expressions[place].content else {
            return Use::Stored;
        };
        if self.found.passed.parameters.contains(&to) {
            Use::Circle(to)
        } else {
            Use::Assigned(to)
        }
    }

    fn sharing_report(&self, value: &SharingValue<'_>) -> Report {
        let name = self.local_text(value.variable);
        let shared = self.shared_at(value.variable, value.node);
        let how = shared.map_or(How::Changes, |shared| shared.how);
        let does = match how {
            How::Changes => format!("changes `{name}`"),
            How::Reads { .. } => format!("reads `{name}`, which changes"),
        };
        let but = self.takes_only(value.because, value.allowed);
        let message = format!("{} {does}, {but}", value.subject);
        let mut report = Report::new(SpecRule::EFF_59, self.place(value.node), message);
        if let How::Reads { changed } = how {
            report = report.label(self.place(changed), format!("`{name}` changes here"));
        }
        match self.help_for_sharing(value.because, how, &name) {
            Some(help) => report.note(help),
            None => report,
        }
    }

    /// What the closure around the code at `node` does with a variable, or what another one does if
    /// that is not known, as for a function that is a parameter.
    fn shared_at(&self, variable: LocalId, node: NodeId) -> Option<Shared> {
        let all = self.shares.all.iter();
        let mut all = all.filter(|shared| shared.variable == variable);
        let first = all.clone().next();
        all.find(|shared| shared.node == node).or(first).copied()
    }

    /// What takes a function that can have only the effects of `row`, as the end of a message.
    fn takes_only(&self, because: Option<Because>, row: TyId) -> String {
        let effects = self.writer().effects(row);
        let effects: Vec<_> = effects.iter().map(|text| format!("`{text}`")).collect();
        let with = if effects.is_empty() {
            "without effects".to_owned()
        } else {
            format!("with no other effects than {}", effects.join(", "))
        };
        match because {
            Some(Because::Argument {
                function: Some(function),
                ..
            }) => format!("but `{}` takes only functions {with}", self.text(function)),
            Some(because) => {
                format!("but {} should be a function {with}", self.subject(because))
            }
            None => format!("but this should be a function {with}"),
        }
    }

    /// What to write: another type for a function of the same package, and other code for one that the
    /// program cannot change.
    fn help_for_sharing(&self, because: Option<Because>, how: How, name: &str) -> Option<String> {
        let copy = format!("write `let now = {name}` before it, and use `now` in it");
        if let Some(Because::Argument {
            function: Some(function),
            callee: Some(callee),
            position,
            ..
        }) = because
        {
            let modules = &self.context.program().modules;
            if modules.package_of(callee.file) == modules.package_of(self.item.file) {
                let written = self.with_effects_of_parameter(callee, position)?;
                return Some(format!("write `{written}`"));
            }
            let function = self.text(function);
            return Some(match how {
                How::Changes => {
                    format!("`{function}` cannot take such a closure; write a `for` loop instead")
                }
                How::Reads { .. } => format!("`{function}` cannot take such a closure; {copy}"),
            });
        }
        if let Some(Because::Argument {
            function: Some(function),
            ..
        }) = because
            && self.is_closure(function)
        {
            let function = self.text(function);
            return Some(format!(
                "write `{function}` as a function outside of this one, as in `fn \
                 {function}[E](body: fn() -> i32 does E) -> i32 does E`"
            ));
        }
        match how {
            How::Changes => None,
            How::Reads { .. } => Some(copy),
        }
    }

    /// Whether a variable with this name holds a closure.
    fn is_closure(&self, name: Symbol) -> bool {
        let mut locals = self.body.locals.iter();
        locals.any(|(local, declared)| declared.name == name && self.closure_named(local).is_some())
    }
}
