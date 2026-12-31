//! A `Result` in a place that needs the value in it, and a `Result` that nobody looks at: mostly a
//! forgotten `?` after a call that can fail (EFF-19, EXP-45). Each call gets one message at the
//! place where the `?` belongs, and the code is checked on as if it was there.

use asterion_diag::{Edge, Edit, Hint, Report};
use asterion_resolve::{
    CalledOn, Constructor, Expr, ExprId, LocalId, Pattern, PatternId, Primitive, Statement,
};
use asterion_span::Symbol;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::traits::search::Search;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Comparison, Origin as Unknown, VariableKind};

/// Where the `?` is missing.
#[derive(Debug, Clone, Copy)]
struct Origin {
    /// The code that gives the `Result`.
    of: ExprId,
    /// Whether it is a call whose function can fail, and not one that gives a `Result` itself.
    can_fail: bool,
}

impl Checker<'_, '_> {
    /// The type of a value that code uses in a way that no `Result` can be used, such as
    /// `load(id).name`. Reports it if it is one.
    pub(crate) fn plain(&mut self, id: ExprId, ty: TyId) -> TyId {
        let Some((ok, error)) = self.parts_of_result(ty) else {
            return ty;
        };
        self.report_forgotten(id, ok, error);
        ok
    }

    /// The type of the value before the dot of `value.name()`. If it is a `Result`, which has no
    /// such function, and the value in it has one, this is reported.
    pub(crate) fn receiver(&mut self, id: ExprId, name: Symbol, ty: TyId) -> TyId {
        match self.parts_of_result(ty) {
            Some((ok, _)) if !self.has_function(ty, name) && self.has_function(ok, name) => {
                self.plain(id, ty)
            }
            None if self.is_question(id) && !self.has_function(ty, name) => {
                let unit = self.unifier.types.primitive(Primitive::Unit);
                let whole = self.result_of(ty, unit);
                match whole.filter(|whole| self.has_function(*whole, name)) {
                    Some(_) => self.report_question_before(id),
                    None => ty,
                }
            }
            Some(_) | None => ty,
        }
    }

    /// Whether the code is a call with a `?` after it.
    fn is_question(&self, id: ExprId) -> bool {
        matches!(self.body.expressions[id].content, Expr::Question(call) if self.is_call(call))
    }

    /// `Result[ok, error]`
    fn result_of(&mut self, ok: TyId, error: TyId) -> Option<TyId> {
        let result = self.context.result()?;
        let ty = Ty::Named(result, Box::new([ok, error]));
        Some(self.unifier.types.add(ty))
    }

    /// Reports the `?` in `f(x)?.unwrap_or(0)`, which needs the `Result`. That its failure goes on is
    /// no mistake of its own then.
    fn report_question_before(&mut self, id: ExprId) -> TyId {
        let Expr::Question(call) = self.body.expressions[id].content else {
            return self.fail_broken(self.node(id), "there is no `?` here");
        };
        let node = self.node(call);
        self.found.missing.retain(|missing| !missing.is_of(node));
        self.report_question_too_much(call)
    }

    /// Whether `value.name()` finds a function for a value of the type `ty`.
    pub(crate) fn has_function(&mut self, ty: TyId, name: Symbol) -> bool {
        !self.is_undecided(ty)
            && (self.has_function_of(ty, name)
                || self
                    .traits_with(name, CalledOn::Value)
                    .into_iter()
                    .any(|of| {
                        let mut search =
                            Search::new(self.context, self.signature, &mut self.unifier);
                        search.is_possible(ty, of).unwrap_or(true)
                    }))
    }

    /// Checks a value that is compared with patterns. A `Result` that is compared with something
    /// other than `Ok` and `Err` is reported, and so is one that has the `Result` in it which the patterns are for.
    pub(crate) fn compared_value(&mut self, value: ExprId, patterns: &[PatternId]) -> TyId {
        let is_result = |pattern: &PatternId| self.fits_only_result(*pattern);
        if self.is_question(value) && patterns.iter().any(is_result) {
            // `match load(id)? { Ok(...) => ... }`: the `?` is too much.
            let node = self.node(value);
            let [ok, error] = [(); 2].map(|()| {
                let origin = Unknown::Result;
                self.unifier.variable(VariableKind::Any, origin, node)
            });
            let want = self.result_of(ok, error).map(|ty| Want {
                ty,
                because: Because::Test,
            });
            let found = self.expr(value, want);
            if let Some(want) = want {
                let _is_result = self.unifier.unify(want.ty, found);
            }
            return found;
        }
        let ty = self.expr(value, None);
        let is_other = patterns.iter().any(|pattern| self.fits_no_result(*pattern));
        if is_other {
            return self.plain(value, ty);
        }
        match self.parts_of_result(ty) {
            Some((ok, error)) if self.are_for_inner(patterns, ok, error) => {
                self.report_forgotten(value, ok, error);
                ok
            }
            Some(_) | None => ty,
        }
    }

    /// Whether a pattern is `Ok(...)` or `Err(...)`.
    fn fits_only_result(&self, pattern: PatternId) -> bool {
        let content = &self.body.patterns[pattern].content;
        if let Pattern::Or(patterns) = content {
            let mut patterns = patterns.iter();
            return patterns.any(|pattern| self.fits_only_result(*pattern));
        }
        matches!(content, Pattern::Constructor { constructor: Constructor::Unqualified { name, .. }, .. }
            if matches!(self.text(*name).as_str(), "Ok" | "Err"))
    }

    /// Whether a pattern is for something that is certainly no `Result`.
    fn fits_no_result(&self, pattern: PatternId) -> bool {
        match &self.body.patterns[pattern].content {
            Pattern::Error(_) | Pattern::Wildcard | Pattern::Variable(_, None) => false,
            Pattern::Variable(_, Some(inner)) => self.fits_no_result(*inner),
            Pattern::Or(patterns) => patterns.iter().any(|pattern| self.fits_no_result(*pattern)),
            Pattern::Constructor { constructor, .. }
            | Pattern::Record {
                constructor: Some(constructor),
                ..
            } => match constructor {
                Constructor::Variant { of, .. } => Some(*of) != self.context.result(),
                Constructor::Unqualified { name, .. } => {
                    !matches!(self.text(*name).as_str(), "Ok" | "Err")
                }
                Constructor::Type(_) | Constructor::Own(_) => true,
            },
            Pattern::Literal(..)
            | Pattern::Record {
                constructor: None, ..
            }
            | Pattern::Tuple(_)
            | Pattern::List { .. }
            | Pattern::Text(_) => true,
        }
    }

    /// Whether `id` is a `Result` where the value in it is needed. Reports it.
    pub(crate) fn is_forgotten(&mut self, id: ExprId, found: TyId, want: Want) -> bool {
        // `load(1) == user`: the first one decides what the other one should be.
        if let Some((ok, error)) = self.parts_of_result(want.ty)
            && let Because::Left(first)
            | Because::Branch(first)
            | Because::Element(Some(first))
            | Because::Assigned(first) = want.because
            && !self.is_result(found)
            // Code that never ends fits beside a `Result` too (TYP-04).
            && !self.unifier.is(found, Primitive::Never)
            && self
                .origin(self.last(first))
                .is_some_and(|origin| origin.can_fail)
            && self.fits(found, ok)
        {
            self.report_forgotten(self.last(first), ok, error);
            return true;
        }
        let Some((ok, error)) = self.parts_of_result(found) else {
            return false;
        };
        if self.is_undecided(want.ty) || self.is_result(want.ty) {
            return false;
        }
        if self.unifier.is(want.ty, Primitive::Unit) && self.report_lost(id, found) {
            return true;
        }
        if !self.fits(ok, want.ty) || self.origin(id).is_none() {
            return false;
        }
        self.report_forgotten(id, ok, error);
        true
    }

    /// Whether a value of the type `ty` can be used where `want` is needed. A number without a
    /// type, and code that never ends, fit.
    fn fits(&mut self, ty: TyId, want: TyId) -> bool {
        !matches!(self.unifier.get(ty), Ty::Error(_))
            && (self.unifier.is(ty, Primitive::Never)
                || self.unifier.compare(ty, want) != Comparison::Different)
    }

    /// The value of a block, or the code itself.
    pub(crate) fn last(&self, id: ExprId) -> ExprId {
        let mut id = id;
        while let Expr::Block {
            value: Some(value), ..
        } = self.body.expressions[id].content
        {
            id = value;
        }
        id
    }

    /// Where a `Result` comes from: a call, or that of the `let` of a variable.
    fn origin(&self, id: ExprId) -> Option<Origin> {
        let of = if let Expr::Local(local) = self.body.expressions[id].content {
            self.value_of_let(local)?
        } else {
            id
        };
        if !self.is_call(of) || self.is_constructor(of) {
            return None;
        }
        let can_fail = self.found.kept.contains(&of);
        Some(Origin { of, can_fail })
    }

    /// The value of the `let` that declares a variable.
    fn value_of_let(&self, local: LocalId) -> Option<ExprId> {
        let blocks = self.body.expressions.iter().filter_map(|(_, expr)| {
            let Expr::Block { statements, .. } = &expr.content else {
                return None;
            };
            Some(statements.iter())
        });
        blocks.flatten().find_map(|statement| {
            let Statement::Let { pattern, value, .. } = statement else {
                return None;
            };
            let content = &self.body.patterns[*pattern].content;
            matches!(content, Pattern::Variable(name, None) if *name == local).then_some(*value)
        })
    }

    /// Reports that the value in the `Result` of `id` is needed, once for each call.
    // [EFF-19], [EFF-54]
    fn report_forgotten(&mut self, id: ExprId, ok: TyId, error: TyId) {
        let origin = self.origin(id).unwrap_or(Origin {
            of: id,
            can_fail: false,
        });
        if !self.found.forgotten.insert(origin.of) {
            return;
        }
        let node = self.node(origin.of);
        let (ok, failure) = (self.writer().text(ok), self.writer().text(error));
        let message = if origin.can_fail {
            let called = self.called_text(origin.of);
            format!(
                "`{called}` can fail, so this is a `Result`, but the code needs the `{ok}` in it"
            )
        } else {
            format!("this is a `Result`, but the code needs the `{ok}` in it")
        };
        let mut report = Report::new(SpecRule::EFF_19, self.place(node), message);
        if origin.of != id {
            report = report.label(self.place(self.node(id)), format!("this should be `{ok}`"));
        }
        if self.is_undecided(error) {
            let how = "the type of the failure is not known here, so write it. If nothing can \
                       fail, write `Never`, as in `let prices: Cache[String, i32, Never] = ...`, \
                       and this is no `Result` any more";
            self.report(report.note(how));
            return;
        }
        let hint = self.question_hint(
            origin.of,
            error,
            "write `?` after it to pass the failure on",
        );
        let look = format!(
            "look at the `Result`, which is `Ok` with the value or `Err` with the `{failure}`"
        );
        let report = match hint {
            Some(hint) => report.hint(hint).note(format!("or {look}")),
            None => report.note(look),
        };
        self.report(report);
    }

    /// Reports a `Result` that nobody uses, as in the line `save(order)`. Returns whether it is one.
    // [EXP-45]
    pub(crate) fn report_lost(&mut self, id: ExprId, ty: TyId) -> bool {
        let id = self.last(id);
        let Some((ok, error)) = self.parts_of_result(ty) else {
            return false;
        };
        if !self.found.forgotten.insert(id) {
            return true;
        }
        let is_kept = self.found.kept.contains(&id);
        let called = self.called_text(id);
        let message = if is_kept {
            format!("`{called}` can fail, but this code ignores its `Result`")
        } else {
            "this `Result` can be a failure, but the code ignores it".to_owned()
        };
        let place = self.place(self.node(id));
        let is_unit = self.unifier.is(ok, Primitive::Unit) || self.unifier.is(ok, Primitive::Never);
        let start = if is_unit {
            "write `?` after it to pass the failure on"
        } else {
            "write `let _ =` before it and `?` after it to pass the failure on without the value"
        };
        let ignored = Edit::Insert {
            location: place,
            side: Edge::Before,
            text: "let _ = ".to_owned(),
        };
        let mut report = Report::new(SpecRule::EXP_45, place, message);
        if let Some(mut hint) = self.question_hint(id, error, start) {
            if !is_unit && !hint.edits.is_empty() {
                hint.edits.insert(0, ignored.clone());
            }
            report = report.hint(hint);
        }
        self.report(if self.is_deferred(id) {
            report.note("write `defer { let _ = ... }` if a failure does not matter here")
        } else {
            report.hint(Hint {
                message: "write `let _ =` before it if a failure does not matter here".to_owned(),
                edits: vec![ignored],
            })
        });
        true
    }

    /// Whether this is all the code of a `defer`, where no `let` can stand.
    fn is_deferred(&self, id: ExprId) -> bool {
        self.body.expressions.iter().any(|(_, expr)| {
            matches!(&expr.content, Expr::Block { statements, .. }
                if statements.contains(&Statement::Defer(id)))
        })
    }
}
