//! A forgotten `try`. A function that can fail gives its value and no `Result`, which people who
//! know other languages expect. Code that uses its result as a `Result` gets one message with the
//! `try`, and is checked on as if it was there (EFF-19).

use asterion_diag::{Edit, Fix, Report};
use asterion_resolve::{Constructor, Expr, ExprId, Pattern, PatternId, Primitive};
use asterion_span::Symbol;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::scopes::{Performed, Scope};
use crate::traits::calls::Form;
use crate::traits::search::Search;
use crate::types::mismatch::Want;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Comparison, VariableKind};

/// How code uses the result of a call as a `Result`.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Used {
    /// It is compared with `Ok` or `Err` after this word.
    Compared(&'static str),
    /// It is the value before the dot of a call of a function of `Result`.
    Method { call: ExprId, name: Symbol },
    /// A `Result` with a value of this type is needed there.
    Needed(TyId),
}

impl Checker<'_, '_> {
    /// Checks the code `value`, whose result is used as a `Result` in the way that `used` says.
    pub(crate) fn as_result(
        &mut self,
        value: ExprId,
        used: Used,
        check: impl FnOnce(&mut Self) -> TyId,
    ) -> TyId {
        if !self.is_call(value) {
            return check(self);
        }
        self.scopes.push(Scope::Handler {
            performed: Vec::new(),
            handled: Vec::new(),
            is_deferred: false,
        });
        let ty = check(self);
        let Some(Scope::Handler { mut performed, .. }) = self.scopes.pop() else {
            return self.fail_broken(self.node(value), "the effects of a call are lost");
        };
        let failure = self.failure_of(&performed);
        let failure = failure.filter(|_| self.is_no_result(ty, used));
        if let Some(effect) = failure {
            for performed in &mut performed {
                performed.caught.push(effect);
            }
        }
        for performed in performed {
            self.pass_on(performed);
        }
        let Some(effect) = failure else { return ty };
        self.report_forgotten_try(value, used);
        match (self.context.result(), self.error_of(effect)) {
            (Some(result), Some(error)) => {
                let ty = Ty::Named(result, Box::new([ty, error]));
                self.unifier.types.add(ty)
            }
            (_, _) => ty,
        }
    }

    /// The type of the value in the `Result` that has to come from an expression, if that is a
    /// call.
    pub(crate) fn needed_result(&self, id: ExprId, want: Option<Want>) -> Option<TyId> {
        let Ty::Named(item, parts) = self.unifier.get(want?.ty) else {
            return None;
        };
        let is_result = Some(*item) == self.context.result();
        let value = parts.first().copied();
        value.filter(|_| is_result && self.is_call(id))
    }

    /// Checks a value that is compared with patterns after `word`.
    pub(crate) fn compared_value(
        &mut self,
        value: ExprId,
        word: &'static str,
        patterns: impl Iterator<Item = PatternId>,
    ) -> TyId {
        if self.compares_with_result(patterns) {
            let used = Used::Compared(word);
            return self.as_result(value, used, |checker| checker.expr(value, None));
        }
        self.expr(value, None)
    }

    pub(crate) fn is_call(&self, id: ExprId) -> bool {
        let content = &self.body.expressions[id].content;
        matches!(content, Expr::Call { .. } | Expr::MethodCall { .. })
    }

    /// The last failure among some effects, which is that of the outermost call.
    fn failure_of(&self, performed: &[Performed]) -> Option<TyId> {
        performed.iter().rev().find_map(|performed| {
            let known = self.unifier.effects(performed.row).known;
            known
                .into_iter()
                .find(|effect| self.error_of(*effect).is_some())
        })
    }

    /// Whether a value of the type `ty` cannot be used as `used` says.
    fn is_no_result(&mut self, ty: TyId, used: Used) -> bool {
        let is_known = self.unifier.kind(ty) != Some(VariableKind::Any);
        let ty_here = self.unifier.get(ty);
        let is_result = matches!(ty_here, Ty::Named(item, _) if Some(*item) == self.context.result())
            || matches!(ty_here, Ty::Error(_) | Ty::Primitive(Primitive::Never));
        let is_fine = match used {
            Used::Method { name, .. } => self.has_function(ty, name),
            Used::Needed(value) => self.unifier.compare(ty, value) == Comparison::Different,
            Used::Compared(_) => false,
        };
        is_known && !is_result && !is_fine
    }

    /// Whether `value.name()` finds a function for a value of the type `ty`.
    pub(crate) fn has_function(&mut self, ty: TyId, name: Symbol) -> bool {
        self.module_function(ty, name).is_some()
            || self.traits_with(name, Form::Value).into_iter().any(|of| {
                let mut search = Search::new(self.context, self.signature, &mut self.unifier);
                search.is_possible(ty, of).unwrap_or(true)
            })
    }

    /// Whether `Result` has a function `name`, and `receiver` is a call that may have forgotten
    /// `try`.
    pub(crate) fn may_need_result(&self, receiver: ExprId, name: Symbol) -> bool {
        let module = self.context.program().modules.find("std/result");
        self.is_call(receiver)
            && module.is_some_and(|module| self.function_of_module(module, name).is_some())
    }

    /// Whether one of these patterns is `Ok` or `Err`.
    pub(crate) fn compares_with_result(
        &self,
        mut patterns: impl Iterator<Item = PatternId>,
    ) -> bool {
        patterns.any(|pattern| {
            let content = &self.body.patterns[pattern].content;
            let content = if let Pattern::Or(patterns) = content {
                patterns
                    .first()
                    .map(|first| &self.body.patterns[*first].content)
            } else {
                Some(content)
            };
            match content {
                Some(Pattern::Constructor {
                    constructor: Constructor::Variant { of, .. },
                    ..
                }) => Some(*of) == self.context.result(),
                Some(Pattern::Constructor {
                    constructor: Constructor::Unqualified { name, .. },
                    ..
                }) => matches!(self.text(*name).as_str(), "Ok" | "Err"),
                _ => false,
            }
        })
    }

    fn report_forgotten_try(&mut self, value: ExprId, used: Used) {
        let (called, call) = (self.called_text(value), self.call_text(value));
        let message = format!("`{called}` fails instead of giving a `Result`");
        let advice = match used {
            Used::Compared("match") => {
                format!("write `try` to look at both cases: `match try {call} {{`")
            }
            Used::Compared(word) => {
                format!("write `try` to look at both cases: `{word} Ok(...) = try {call}`")
            }
            Used::Needed(_) => format!("write `try` to get one: `try {call}`"),
            Used::Method { call: whole, name } => {
                let name = self.text(name);
                let has_try = self.is_after_try(whole);
                if has_try {
                    self.found.moved_tries.push(whole);
                }
                let why = if has_try {
                    "`try` is for all that follows it, so put it and the call in parentheses"
                } else {
                    "write `try` and parentheses around the call"
                };
                format!("{why}: `(try {call}).{name}(...)`")
            }
        };
        let place = self.place(self.node(value));
        let fix = Fix::new("write `try` before the call", Edit::Try(place));
        let report = Report::new(SpecRule::EFF_19, place, message);
        self.report(report.note(advice).fix(fix));
    }

    /// Whether the code is what a `try` is for.
    fn is_after_try(&self, id: ExprId) -> bool {
        let mut expressions = self.body.expressions.iter();
        expressions.any(|(_, expr)| expr.content == Expr::Try(id))
    }
}
