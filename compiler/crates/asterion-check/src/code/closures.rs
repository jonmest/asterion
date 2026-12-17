//! Closures (section 7 of the expressions chapter).

use asterion_resolve::{Closure, ClosureParameter, Expr, ExprId, Primitive, TypeId};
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

impl Checker<'_, '_> {
    // [EXP-26], [EXP-27]
    pub(crate) fn closure(&mut self, closure: &Closure, node: NodeId, want: Option<Want>) -> TyId {
        let wanted = match want.map(|want| self.unifier.get(want.ty)) {
            Some(Ty::Function(function)) => Some(function.clone()),
            _ => None,
        };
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
            let result = checker.in_function(row, Limit::Closure, |checker| {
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
                let because = Because::ClosureResult;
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
                because: Because::ClosureResult,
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
