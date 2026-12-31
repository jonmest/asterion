//! Closures (section 7 of the expressions chapter).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{
    Argument, Closure, ClosureForm, ClosureParameter, Expr, ExprId, Pattern, Primitive, TypeId,
};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls;
use crate::code::effects::resume::Impossible;
use crate::code::effects::scopes::{Limit, Scope};
use crate::types::mismatch::{Because, Want};
use crate::types::modes::Parameter;
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::{Origin, VariableKind};

impl Checker<'_, '_> {
    // [EXP-26], [EXP-27]
    pub(crate) fn closure(&mut self, id: ExprId, closure: &Closure, want: Option<Want>) -> TyId {
        let node = self.node(id);
        let wanted = match want.map(|want| self.unifier.get(want.ty)) {
            Some(Ty::Function(function)) => Some(function.clone()),
            _ => None,
        };
        if self.block_form(id).is_some()
            && let Some(error) = self.misplaced_block(closure, want, wanted.as_ref(), node)
        {
            return error;
        }
        if let Some(Function { parameters, .. }) = &wanted
            && parameters.len() != closure.parameters.len()
        {
            self.wrong_count(closure, parameters, want, node);
            return want.map_or_else(|| self.lost_variable(node), |want| want.ty);
        }
        if let Some(want) = want {
            self.shares.because.insert(id, want.because);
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
            let (result, row) = checker.closure_code(id, closure, row, wanted);
            let function = Function {
                parameters,
                local,
                result,
                row,
            };
            checker.unifier.types.add(Ty::Function(function))
        })
    }

    /// Reports a closure that has more or fewer parameters than it gets.
    fn wrong_count(
        &mut self,
        closure: &Closure,
        parameters: &[TyId],
        want: Option<Want>,
        node: NodeId,
    ) {
        let (expected, found) = (parameters.len(), closure.parameters.len());
        let expected = calls::count(expected, "parameter");
        let message = if closure.form == ClosureForm::Gap {
            format!("this should be a function with {expected}, but `_` makes one with 1")
        } else {
            format!("this closure should have {expected}, but has {found}")
        };
        let report = Report::new(SpecRule::EXP_27, self.place(node), message);
        if closure.form == ClosureForm::Gap {
            let advice = "write a closure, as in `fn(a, b) f(a, b)`";
            self.report(report.note(advice));
            return;
        }
        let advice = self.parameters_advice(closure, parameters, want);
        self.report(advice.into_iter().fold(report, Report::note));
    }

    /// What to write instead of a closure with several parameters where a function calls it with one: a
    /// pattern for a tuple, such as the pair of a key and its value, or a comparison for another function.
    fn parameters_advice(
        &self,
        closure: &Closure,
        parameters: &[TyId],
        want: Option<Want>,
    ) -> Option<String> {
        let [only] = parameters else { return None };
        let count = closure.parameters.len();
        if let Ty::Tuple(parts) = self.unifier.get(*only)
            && parts.len() == count
        {
            let names = closure.parameters.iter().map(|parameter| {
                let pattern = &self.body.patterns[parameter.pattern].content;
                if let Pattern::Variable(local, None) = *pattern {
                    self.text(self.body.locals[local].name)
                } else {
                    "_".to_owned()
                }
            });
            let names: Vec<_> = names.collect();
            return Some(format!(
                "it gets one value, which is a tuple: write `fn(({})) ...`",
                names.join(", ")
            ));
        }
        let Because::Argument {
            function: Some(name),
            callee: Some(callee),
            ..
        } = want?.because
        else {
            return None;
        };
        let name = self.text(name);
        let is_by_key = ["sort_by", "min_by", "max_by"].contains(&name.as_str())
            && self.context.program().modules.is_in_library(callee.file);
        (is_by_key && count == 2).then(|| {
            format!(
                "`{name}` takes a function that gives the key of one element, as in \
                 `fn(item) item.name`; for a comparison there is `sort_with`"
            )
        })
    }

    /// The report that the type of a parameter of a closure has to be known at `node`, where
    /// `need` says why, if the unknown type `ty` is that of such a parameter (TYP-41).
    pub(crate) fn unknown_parameter(
        &mut self,
        rule: SpecRule,
        node: NodeId,
        ty: TyId,
        need: &str,
    ) -> Option<Report> {
        let (parameter, name) = self.closure_parameter_of(ty)?;
        let name = self.text(name);
        let message = format!("the type of `{name}` has to be known{need}");
        let report = Report::new(rule, self.place(parameter), message);
        let report = report.label(self.place(node), "this code needs its type");
        Some(report.hint(self.annotated_parameter(&name, parameter, node)))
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
    pub(super) fn quiet_parameter_annotation(&mut self, annotation: TypeId) -> Parameter {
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

    /// Checks the code of a closure with the effects `row`. Returns its result, and all of its effects:
    /// those of variables that it shares are found from the code also if the others are written, because a
    /// program cannot write them (EFF-59).
    fn closure_code(
        &mut self,
        id: ExprId,
        closure: &Closure,
        row: TyId,
        wanted: Option<TyId>,
    ) -> (TyId, TyId) {
        let shared = closure.effects.is_some().then(|| {
            let kind = VariableKind::Row;
            self.unifier.variable(kind, Origin::Effects, self.node(id))
        });
        let scope = Scope::Function {
            row,
            limit: limit(closure.form),
            closure: Some(id),
            shared,
        };
        let gives_anything = self.gives_anything(wanted, row);
        let result = self.in_scope(scope, |checker| {
            let result = checker.without_resume(Impossible::Closure, |checker| {
                checker.closure_result(closure, wanted)
            });
            checker.share(id);
            result
        });
        if gives_anything {
            self.check_kept_failure(id, closure);
        }
        let row = shared.map_or(row, |shared| self.with_more(row, shared));
        (result, row)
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
    pub(crate) fn never_ends(&self, id: ExprId) -> bool {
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
        ClosureForm::Fn | ClosureForm::Gap => Limit::Closure,
        ClosureForm::BlockAfterCall => Limit::BlockAfterCall,
        ClosureForm::With => Limit::With,
    }
}
