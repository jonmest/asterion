//! Closures (section 7 of the expressions chapter).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{
    Argument, Closure, ClosureForm, ClosureParameter, Expr, ExprId, LocalId, PatternId, Primitive,
    TypeId,
};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls;
use crate::code::effects::resume::Impossible;
use crate::code::effects::scopes::Limit;
use crate::types::mismatch::{Because, Want};
use crate::types::modes::Parameter;
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::{Origin, VariableKind};

/// A closure bound by `let` with parameters whose types are not written. Its body is checked once
/// the code after it has given them types, or at the end of its block (TYP-41).
pub(crate) struct Later {
    pattern: PatternId,
    /// The variables that the closure can see, for its holes.
    visible: Vec<LocalId>,
    value: ExprId,
    /// The type of the closure, which its uses see before its body is checked.
    ty: TyId,
    /// The types of the parameters whose types are not written.
    unwritten: Vec<TyId>,
}

impl Checker<'_, '_> {
    // [EXP-26], [EXP-27]
    pub(crate) fn closure(&mut self, closure: &Closure, node: NodeId, want: Option<Want>) -> TyId {
        let wanted = match want.map(|want| self.unifier.get(want.ty)) {
            Some(Ty::Function(function)) => Some(function.clone()),
            _ => None,
        };
        if closure.form == ClosureForm::BlockAfterCall
            && let Some(error) = self.misplaced_block(want, wanted.as_ref(), node)
        {
            return error;
        }
        if let Some(Function { parameters, .. }) = &wanted
            && parameters.len() != closure.parameters.len()
        {
            let (expected, found) = (parameters.len(), closure.parameters.len());
            let message = format!(
                "this closure should have {}, but has {found}",
                calls::count(expected, "parameter")
            );
            self.fail(SpecRule::EXP_27, node, message);
            return want.map_or_else(|| self.lost_variable(node), |want| want.ty);
        }
        self.scoped(|checker| {
            let wanted_parameters = wanted.iter().flat_map(|function| {
                let parameters = function.parameters.iter().zip(&function.local);
                parameters.map(|(ty, is_local)| Parameter {
                    ty: *ty,
                    is_local: *is_local,
                })
            });
            let mut wanted_parameters = wanted_parameters.collect::<Vec<_>>().into_iter();
            let parameters = closure.parameters.iter().map(|parameter| {
                let wanted = wanted_parameters.next();
                checker.closure_parameter(*parameter, wanted)
            });
            let parameters: Vec<Parameter> = parameters.collect();
            for (written, parameter) in closure.parameters.iter().zip(&parameters) {
                if parameter.is_local {
                    checker.found.passed.local.insert(written.pattern);
                }
            }
            let local = parameters
                .iter()
                .map(|parameter| parameter.is_local)
                .collect();
            let parameters = parameters.iter().map(|parameter| parameter.ty).collect();
            let row = checker.closure_row(closure, wanted.as_ref(), node);
            let wanted = wanted.map(|function| function.result);
            let result = checker.in_function(row, limit(closure.form), |checker| {
                checker.without_resume(Impossible::Closure, |checker| {
                    checker.closure_result(closure, wanted)
                })
            });
            let function = Function {
                parameters,
                local,
                result,
                row,
            };
            checker.unifier.types.add(Ty::Function(function))
        })
    }

    /// Lets the body of a closure that `let` binds wait until the code after it decides the types
    /// of its parameters, if some are not written (TYP-41). Returns whether it waits.
    pub(crate) fn wait_for_uses(&mut self, pattern: PatternId, value: ExprId) -> bool {
        let body = self.body;
        let Expr::Closure(closure) = &body.expressions[value].content else {
            return false;
        };
        let is_written = |parameter: &ClosureParameter| parameter.annotation.is_some();
        // Written effects are checked with the body, so such a closure does not wait.
        let is_plain = closure.form == ClosureForm::Fn && closure.effects.is_none();
        if !is_plain || closure.parameters.iter().all(is_written) {
            return false;
        }
        let mut unwritten = Vec::new();
        let mut parameters = Vec::new();
        let mut local = Vec::new();
        for parameter in &closure.parameters {
            let own = if let Some(annotation) = parameter.annotation {
                self.quiet_parameter_annotation(annotation)
            } else {
                let node = body.patterns[parameter.pattern].node;
                let ty = self
                    .unifier
                    .variable(VariableKind::Any, Origin::Parameter, node);
                unwritten.push(ty);
                Parameter {
                    ty,
                    is_local: false,
                }
            };
            parameters.push(own.ty);
            local.push(own.is_local);
        }
        let node = self.node(closure.value);
        let result = self
            .unifier
            .variable(VariableKind::Any, Origin::Result, node);
        let row = self
            .unifier
            .variable(VariableKind::Row, Origin::Effects, self.node(value));
        let function = Function {
            parameters: parameters.into(),
            local: local.into(),
            result,
            row,
        };
        let ty = self.unifier.types.add(Ty::Function(function));
        let visible = self.visible.clone();
        self.only_pattern(pattern, ty);
        self.later.push(Some(Later {
            pattern,
            visible,
            value,
            ty,
            unwritten,
        }));
        true
    }

    /// Checks the bodies of the closures whose parameters now have types. This happens after each
    /// statement and each call, so that the effects and results of later calls are known.
    pub(crate) fn check_decided_closures(&mut self) {
        self.check_closures_where(|checker, later| {
            let is_known = |ty: &TyId| checker.unifier.kind(*ty) != Some(VariableKind::Any);
            later.unwritten.iter().all(is_known)
        });
    }

    /// Checks the bodies of the closures whose types contain the unknown type `ty`, because code
    /// needs to know it now, and only their bodies can say what it is.
    pub(crate) fn check_closures_for(&mut self, ty: TyId) {
        if self.later.is_empty() || self.unifier.kind(ty) != Some(VariableKind::Any) {
            return;
        }
        let ty = self.unifier.resolve(ty);
        self.check_closures_where(|checker, later| {
            checker.unifier.variables_in(later.ty).contains(&ty)
        });
    }

    fn check_closures_where(&mut self, is_ready: impl Fn(&Self, &Later) -> bool) {
        for index in 0..self.later.len() {
            let slot = self.later.get(index).and_then(Option::as_ref);
            if !slot.is_some_and(|later| is_ready(self, later)) {
                continue;
            }
            if let Some(later) = self.later.get_mut(index).and_then(Option::take) {
                self.check_later(&later);
            }
        }
    }

    /// Checks the bodies of the closures of a block that still wait, at its end.
    pub(crate) fn check_closures_from(&mut self, first: usize) {
        let waiting: Vec<_> = self.later.drain(first..).flatten().collect();
        for later in waiting {
            self.check_later(&later);
        }
    }

    fn check_later(&mut self, later: &Later) {
        let body = self.body;
        let Expr::Closure(closure) = &body.expressions[later.value].content else {
            self.broken(
                self.node(later.value),
                "a closure that waits is not a closure",
            );
            return;
        };
        let want = Want {
            ty: later.ty,
            because: Because::ClosureParameter,
        };
        // The body is checked as where it is written: the calls around a use do not decide its
        // effects (TYP-40), and its holes see the variables there.
        let within = mem::take(&mut self.within);
        let visible = mem::replace(&mut self.visible, later.visible.clone());
        self.lets.push(Some(later.pattern));
        let ty = self.closure(closure, self.node(later.value), Some(want));
        self.lets.pop();
        self.visible = visible;
        self.within = within;
        self.record_expr(later.value, ty);
        if self.unifier.unify(later.ty, ty).is_err() {
            let message = "a closure that waited has another type than its uses saw";
            self.broken(self.node(later.value), message);
        }
    }

    /// The report that the type of a parameter of a closure has to be known at `node`, where
    /// `need` says why, if the unknown type `ty` is that of such a parameter (TYP-41).
    pub(crate) fn unknown_parameter(
        &self,
        rule: SpecRule,
        node: NodeId,
        ty: TyId,
        need: &str,
    ) -> Option<Report> {
        let (parameter, name) = self.closure_parameter_of(ty)?;
        let name = self.text(name);
        let message = format!("the type of `{name}` has to be known{need}");
        let report = Report::new(rule, self.place(parameter), message);
        let report = report.label(self.place(node), "it is needed here");
        Some(report.note(format!(
            "write it after the parameter, as in `fn({name}: i32)`"
        )))
    }

    /// Whether an argument is a block after the call (EXP-50).
    pub(crate) fn is_block(&self, argument: ExprId) -> bool {
        let content = &self.body.expressions[argument].content;
        matches!(content, Expr::Closure(closure) if closure.form == ClosureForm::BlockAfterCall)
    }

    /// Reports that what is called at `node` is a `ty` and not a function. Returns the type that
    /// stands for the error.
    pub(crate) fn not_a_function(
        &mut self,
        node: NodeId,
        ty: TyId,
        arguments: &[Argument],
    ) -> TyId {
        let ty = self.writer().text(ty);
        let report = Report::new(
            SpecRule::EXP_08,
            self.place(node),
            format!("this is `{ty}`, not a function"),
        );
        let has_block = arguments
            .last()
            .is_some_and(|last| self.is_block(last.value));
        let report = if has_block {
            report.note("a block after a name calls it, with the block as the last argument")
        } else {
            report
        };
        let error = self.report(report);
        self.poison(error)
    }

    /// Whether the code at `node` is a block after a call.
    pub(crate) fn is_block_at(&self, node: NodeId) -> bool {
        let mut expressions = self.body.expressions.iter();
        expressions.any(|(id, expr)| expr.node == node && self.is_block(id))
    }

    /// Reports a block after a call whose function does not take a function without parameters
    /// as the last argument (EXP-50). Returns the type that the code around it wants.
    fn misplaced_block(
        &mut self,
        want: Option<Want>,
        wanted: Option<&Function>,
        node: NodeId,
    ) -> Option<TyId> {
        let want = want?;
        let subject = self.subject(want.because);
        let message = match (wanted, self.unifier.get(want.ty)) {
            (Some(function), _) if function.parameters.is_empty() => return None,
            (Some(function), _) => {
                let count = calls::count(function.parameters.len(), "parameter");
                format!("{subject} takes {count}, but a block after a call has none")
            }
            (None, Ty::Variable(_) | Ty::Associated(_) | Ty::Error(_)) => return None,
            (
                None,
                Ty::Primitive(_)
                | Ty::Array(_)
                | Ty::Named(..)
                | Ty::Param(_)
                | Ty::Tuple(_)
                | Ty::Row(_)
                | Ty::Effect(..)
                | Ty::Function(_),
            ) => {
                let ty = self.writer().text(want.ty);
                format!("{subject} is `{ty}`, not a function, so no block can follow the call")
            }
        };
        let report = Report::new(SpecRule::EXP_50, self.place(node), message);
        let report = report.note("a block after a call is a function without parameters");
        self.report(report);
        Some(want.ty)
    }

    /// Lets the types that are written for all parameters of a closure that is an argument decide
    /// the types of its parameter in `parameters` before the body of the closure is checked, so
    /// that the other arguments of the call can use them (TYP-40). `at` is the position of the
    /// parameter of each argument.
    pub(crate) fn use_written_parameters(
        &mut self,
        parameters: &[TyId],
        arguments: &[Argument],
        at: &[usize],
    ) {
        for (argument, position) in arguments.iter().zip(at) {
            if let Some(parameter) = parameters.get(*position) {
                self.use_written_signature(argument.value, *parameter);
            }
        }
    }

    /// The same for one argument. The closure itself is checked later, and reports what does not
    /// fit.
    fn use_written_signature(&mut self, argument: ExprId, want: TyId) {
        let body = self.body;
        let Expr::Closure(closure) = &body.expressions[argument].content else {
            return;
        };
        let Ty::Function(wanted) = self.unifier.get(want) else {
            return;
        };
        let wanted = wanted.parameters.clone();
        let written: Option<Vec<TypeId>> = closure
            .parameters
            .iter()
            .map(|parameter| parameter.annotation)
            .collect();
        let Some(written) = written.filter(|written| written.len() == wanted.len()) else {
            return;
        };
        for (annotation, wanted) in written.into_iter().zip(wanted) {
            let ty = self.quiet_parameter_annotation(annotation).ty;
            // If they do not fit, checking the closure reports it.
            let _is_possible = self.unifier.unify(wanted, ty);
        }
    }

    /// The type that is written for a parameter of a closure, without reporting anything: that
    /// happens when the closure is checked.
    fn quiet_parameter_annotation(&mut self, annotation: TypeId) -> Parameter {
        let diagnostics = mem::take(&mut self.diagnostics);
        let (error, named, waiting) = (self.error, self.found.named.len(), self.waiting.len());
        let parameter = self.parameter_annotation(annotation);
        self.diagnostics = diagnostics;
        self.error = error;
        self.found.named.truncate(named);
        self.waiting.truncate(waiting);
        parameter
    }

    fn closure_parameter(
        &mut self,
        ClosureParameter {
            pattern,
            annotation,
        }: ClosureParameter,
        wanted: Option<Parameter>,
    ) -> Parameter {
        let node = self.body.patterns[pattern].node;
        let own = match (annotation, wanted) {
            (Some(annotation), wanted) => {
                let own = self.parameter_annotation(annotation);
                if let Some(wanted) = wanted {
                    let because = Because::ClosureParameter;
                    let want = Want {
                        ty: wanted.ty,
                        because,
                    };
                    self.agree(own.ty, want, annotation);
                }
                own
            }
            (None, Some(wanted)) => wanted,
            (None, None) => {
                let kind = VariableKind::Any;
                let ty = self.unifier.variable(kind, Origin::Parameter, node);
                Parameter {
                    ty,
                    is_local: false,
                }
            }
        };
        self.only_pattern(pattern, own.ty);
        // If the two are different, that has been reported, so the code around it may continue.
        Parameter {
            ty: wanted.map_or(own.ty, |wanted| wanted.ty),
            is_local: own.is_local,
        }
    }

    /// Checks a type that is written in a closure against the one that the code around it needs.
    fn agree(&mut self, ty: TyId, want: Want, annotation: TypeId) {
        // Unlike a value, a type that is written down has to be exactly the same, even `Never`.
        if let Err(mismatch) = self.unifier.unify(want.ty, ty) {
            let node = self.body.types[annotation].node;
            let report = self.mismatch(mismatch, ty, want, node);
            self.report(report);
        }
    }

    /// The effects that a closure may have: what is written, what the code around it allows, or
    /// whatever it needs.
    fn closure_row(&mut self, closure: &Closure, wanted: Option<&Function>, node: NodeId) -> TyId {
        if let Some(row) = &closure.effects {
            return self.written_row(row, node);
        }
        let unknown = || {
            let kind = VariableKind::Row;
            self.unifier.variable(kind, Origin::Effects, node)
        };
        wanted.map_or_else(unknown, |function| function.row)
    }

    fn closure_result(&mut self, closure: &Closure, wanted: Option<TyId>) -> TyId {
        let want = if let Some(result) = closure.result {
            let ty = self.annotation(result);
            if let Some(wanted) = wanted {
                let because = Because::ClosureResult(closure.form);
                let want = Want {
                    ty: wanted,
                    because,
                };
                self.agree(ty, want, result);
            }
            Want {
                ty,
                because: Because::Annotation(self.body.types[result].node),
            }
        } else {
            let unknown = || {
                let node = self.node(closure.value);
                let kind = VariableKind::Any;
                self.unifier.variable(kind, Origin::Result, node)
            };
            Want {
                ty: wanted.unwrap_or_else(unknown),
                because: Because::ClosureResult(closure.form),
            }
        };
        self.results.push(want);
        self.expr(closure.value, Some(want));
        self.results.pop();
        if self.unifier.kind(want.ty) == Some(VariableKind::Any) && self.never_ends(closure.value) {
            let never = self.unifier.types.primitive(Primitive::Never);
            // An unknown type can become any other.
            let _is_possible = self.unifier.unify(want.ty, never);
        }
        wanted.unwrap_or(want.ty)
    }

    /// Whether an expression that was checked has no value, because it never gets there.
    fn never_ends(&self, id: ExprId) -> bool {
        if let Expr::Block { value, .. } = self.body.expressions[id].content {
            return value.is_some_and(|value| self.never_ends(value));
        }
        let ty = self.found.type_of(id);
        ty.is_some_and(|ty| self.unifier.is(ty, Primitive::Never))
    }
}

/// What limits the effects of a closure, which messages call by how it is written.
fn limit(form: ClosureForm) -> Limit {
    match form {
        ClosureForm::Fn => Limit::Closure,
        ClosureForm::BlockAfterCall => Limit::BlockAfterCall,
    }
}
