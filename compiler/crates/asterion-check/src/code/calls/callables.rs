//! Calls of functions, closures, and constructors (section 3 of the expressions chapter).

use asterion_resolve::{Argument, DefaultValue, Expr, ExprId, FunctionOwner, SignatureKind};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checked::Use;
use crate::checker::Checker;
use crate::code::calls::compared::WrongNumber;
use crate::types::mismatch::{Because, Want};
use crate::types::modes;
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::VariableKind;
use crate::types::written;
use crate::types::written::{Source, Written};

/// Something that can be called.
pub(crate) struct Callable {
    /// Its declaration, if it is a declared function.
    pub(crate) item: Option<ItemId>,
    /// Its name, if it has one.
    pub(crate) name: Option<Symbol>,
    pub(crate) parameters: Box<[TyId]>,
    /// Which parameters do not keep their argument (MODE-41).
    pub(crate) local: Box<[bool]>,
    /// The names of the parameters, if arguments can use them.
    pub(crate) names: Option<Vec<Symbol>>,
    /// The default values of the parameters of a declared function (EXP-08), or nothing.
    pub(crate) defaults: Box<[Option<DefaultValue>]>,
    pub(crate) result: TyId,
    /// Its effects.
    pub(crate) row: TyId,
}

impl Callable {
    /// The default value of the parameter at `position`, if it has one.
    pub(crate) fn default_of(&self, position: usize) -> Option<DefaultValue> {
        self.defaults.get(position).copied().flatten()
    }

    pub(crate) fn has_defaults(&self) -> bool {
        self.defaults.iter().any(Option::is_some)
    }

    pub(crate) fn ty(&self) -> Ty {
        Ty::Function(Function {
            parameters: self.parameters.clone(),
            local: self.local.clone(),
            result: self.result,
            row: self.row,
        })
    }
}

/// The call site being matched against a [`Callable`].
#[derive(Clone, Copy)]
pub(crate) struct Call<'arguments> {
    pub(crate) id: ExprId,
    pub(crate) arguments: &'arguments [Argument],
    pub(crate) want: Option<Want>,
    pub(crate) taken: usize,
}

/// `1 argument`, `2 arguments`
pub(crate) fn count(number: usize, what: &str) -> String {
    match number {
        0 => format!("no {what}s"),
        1 => format!("1 {what}"),
        _ => format!("{number} {what}s"),
    }
}

impl Checker<'_, '_> {
    pub(crate) fn call(
        &mut self,
        id: ExprId,
        function: ExprId,
        arguments: &[Argument],
        want: Option<Want>,
    ) -> TyId {
        if self.body.expressions[function].content == Expr::Resume {
            return self.call_resume(id, function, arguments);
        }
        match self.callable(function, want, arguments) {
            Ok(callable) => {
                let call = Call {
                    id,
                    arguments,
                    want,
                    taken: 0,
                };
                self.finish_call(call, &callable)
            }
            Err(error) => {
                self.check_alone(arguments);
                error
            }
        }
    }

    /// Finds further mistakes in the arguments of a call that makes no sense. What the call would
    /// say about them, such as the type of a closure or of a variant, is not missing.
    pub(crate) fn check_alone(&mut self, arguments: &[Argument]) {
        let because = Because::ClosureParameter;
        for argument in arguments {
            let error = self.error;
            let ty = error.map(|error| self.unifier.types.error(error));
            self.expr(argument.value, ty.map(|ty| Want { ty, because }));
        }
    }

    /// Finds out what is called with `arguments`, or returns the type of an error.
    pub(crate) fn callable(
        &mut self,
        function: ExprId,
        want: Option<Want>,
        arguments: &[Argument],
    ) -> Result<Callable, TyId> {
        let node = self.node(function);
        let content = &self.body.expressions[function].content;
        if let Some(callable) = self.declared_function(function, node) {
            let callable = callable?;
            let ty = self.unifier.types.add(callable.ty());
            self.record_expr(function, ty);
            return Ok(callable);
        }
        if let Expr::Constructor(constructor) = *content {
            let want = want.map(|want| want.ty);
            return self.creating(function, constructor, want, node);
        }
        let wanted = self.wanted_by_arguments(function, arguments);
        let ty = self.expr(function, wanted);
        let ty = self.plain(function, ty);
        self.find_out(ty, node);
        let name = if let Expr::Local(local) = *content {
            self.written_name(local)
        } else if let Expr::Const(ItemId { name, .. }) | Expr::Field { name, .. } = *content {
            Some(name)
        } else {
            None
        };
        match self.unifier.get(ty).clone() {
            Ty::Function(function) => Ok(Callable {
                item: None,
                name,
                parameters: function.parameters,
                local: function.local,
                names: None,
                defaults: Box::default(),
                result: function.result,
                row: function.row,
            }),
            Ty::Error(_) => Err(ty),
            Ty::Variable(_) if self.unifier.kind(ty) == Some(VariableKind::Any) => {
                Err(self.needs_type(SpecRule::TYP_41, node, ty, " before it is called"))
            }
            Ty::Variable(_)
            | Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_) => Err(self
                .report_piped(function, Some(ty))
                .unwrap_or_else(|| self.not_a_function(node, ty, arguments))),
        }
    }

    /// The function that a name such as `add` or `Shape.area` stands for, if it is one.
    fn declared_function(&mut self, id: ExprId, node: NodeId) -> Option<Result<Callable, TyId>> {
        let content = &self.body.expressions[id].content;
        if let Expr::Function(item) = *content {
            Some(self.function(id, item, node))
        } else if let Expr::Operation { effect, name } = *content {
            Some(self.operation(id, effect, name, node))
        } else if let Expr::FunctionOf { of, name } = *content {
            Some(match of {
                FunctionOwner::Trait(of) => self.function_of_trait(id, of, name, node),
                FunctionOwner::Param(of) => self.function_of_parameter(id, of, name, node),
                FunctionOwner::Primitive(of) => {
                    let ty = self.unifier.types.primitive(of);
                    self.function_of_type(id, ty, name, node)
                }
                FunctionOwner::Array => {
                    let element = self.unknown_element(node);
                    let ty = self.unifier.types.add(Ty::Array(element));
                    self.function_of_type(id, ty, name, node)
                }
                FunctionOwner::Declared(item) => {
                    let ty = self.created(item, None, node).ty;
                    self.function_of_type(id, ty, name, node)
                }
                FunctionOwner::Effect { effect, function } => {
                    self.function_of_effect(id, effect, function, node)
                }
                FunctionOwner::Own => match self.created_by_self(None, node) {
                    Ok(created) => self.function_of_type(id, created.ty, name, node),
                    Err(error) => Err(self.poison(error)),
                },
            })
        } else {
            None
        }
    }

    /// Looks up a function and gives it new type arguments.
    pub(crate) fn function(
        &mut self,
        id: ExprId,
        item: ItemId,
        node: NodeId,
    ) -> Result<Callable, TyId> {
        let Some(signature) = (self.context.signatures)(item) else {
            let error = self.broken(node, "a function has no signature");
            return Err(self.poison(error));
        };
        let SignatureKind::Function(function) = &signature.kind else {
            let error = self.broken(node, "this is not a function");
            return Err(self.poison(error));
        };
        if function.finds_effects {
            return Err(self.called_main(node));
        }
        // What follows from a mistake in the function is not one of its callers.
        self.note_failed(signature.error());
        let arguments = self.fresh(signature, item.name, node);
        let source = Source::new(signature, &arguments);
        let types = Written::silent(self.context, item, &mut self.unifier.types, |written| {
            written::function_types(written, function, source)
        });
        let mut types = types.change(|ty| self.simplify(ty, node));
        let from_trait = modes::from_trait(item, signature, &self.context);
        modes::with_trait(
            &mut types.local,
            &from_trait,
            &types.parameters,
            &self.unifier.types,
        );
        self.fix_types(signature, &arguments, node);
        self.fill_needs_of_self(signature, &arguments, node);
        let used = Use {
            item,
            arguments,
            evidence: Box::default(),
            node,
        };
        self.record_function(id, used);
        let names = function.parameters.iter().map(|parameter| parameter.name);
        let defaults = function.parameters.iter();
        let defaults = defaults.map(|parameter| parameter.default.map(|default| default.value));
        Ok(Callable {
            item: Some(item),
            name: Some(item.name),
            parameters: types.parameters,
            local: types.local,
            names: Some(names.collect()),
            defaults: defaults.collect(),
            result: types.result,
            row: types.row,
        })
    }

    /// Matches arguments to parameters (skipping the first `call.taken` already bound), checks
    /// them, and returns the type of what the call gives.
    pub(crate) fn finish_call(&mut self, call: Call<'_>, callable: &Callable) -> TyId {
        let matched = match self.positions(callable, call.arguments, call.taken) {
            Ok(matched) => matched,
            Err(wrong) => {
                if wrong.as_ref().is_some_and(WrongNumber::is_missing)
                    && let Some(error) = self.report_piped(call.id, None)
                {
                    self.check_alone(call.arguments);
                    return error;
                }
                self.check_alone(call.arguments);
                if let Some(wrong) = wrong {
                    self.report_wrong_number(&call, callable, wrong);
                    // That it gives no function is no mistake of its own then.
                    let is_piped = self.body.piped.iter().any(|piped| piped.call == call.id);
                    if is_piped && let Some(error) = self.error {
                        return self.poison(error);
                    }
                }
                // What is after the call is checked as if the arguments were right.
                let expected = self.expected(&call, callable);
                return self.give(&call, callable, &expected);
            }
        };
        self.record_defaults(call.id, callable, &matched.defaulted);
        let positions = matched.positions;
        let expected = self.expected(&call, callable);
        self.use_expected(callable, &expected);
        self.settle_associated_types();
        let within = self.within.len();
        self.find_swapped(callable, call.arguments, &positions, |checker| {
            let failures = expected.destination;
            checker.check_arguments(callable, call.arguments, &positions, failures);
        });
        self.within.truncate(within);
        self.check_decided_closures();
        self.found.arguments.insert(call.id, positions.into());
        self.give(&call, callable, &expected)
    }

    /// The type of a function, constant, or constructor that is not called.
    pub(crate) fn name(&mut self, id: ExprId, node: NodeId, want: Option<Want>) -> TyId {
        match self.declared_function(id, node) {
            Some(Ok(function)) => {
                self.refuse_defaults_of_value(&function, node);
                return self.unifier.types.add(function.ty());
            }
            Some(Err(error)) => return error,
            None => {}
        }
        let content = &self.body.expressions[id].content;
        if let Expr::Constructor(constructor) = *content {
            return self.uncalled(id, constructor, want.map(|want| want.ty), node);
        }
        if let Expr::Const(item) = *content {
            return self.constant(item, node);
        }
        let error = self.broken(node, "this is not a name");
        self.poison(error)
    }

    pub(crate) fn constant(&mut self, item: ItemId, node: NodeId) -> TyId {
        if let Some(signature) = (self.context.signatures)(item)
            && let SignatureKind::Const(ty) = signature.kind
        {
            let source = Source::new(signature, &[]);
            return Written::silent(self.context, item, &mut self.unifier.types, |written| {
                written.ty(ty, source)
            });
        }
        let error = self.broken(node, "this is not a constant");
        self.poison(error)
    }
}
