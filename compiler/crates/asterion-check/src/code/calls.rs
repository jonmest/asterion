//! Calls of functions, closures, and constructors (section 3 of the expressions chapter).

use asterion_diag::Report;
use asterion_resolve::{Argument, Constructor, Expr, ExprId, FunctionOwner, SignatureKind};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checked::Use;
use crate::checker::Checker;
use crate::code::constructors::{Content, TypedField};
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::VariableKind;
use crate::types::written;
use crate::types::written::{Source, Written};

/// Something that can be called.
pub(crate) struct Callable {
    /// Its name, if it has one.
    pub(crate) name: Option<Symbol>,
    pub(crate) parameters: Box<[TyId]>,
    /// The names of the parameters, if arguments can use them.
    pub(crate) names: Option<Vec<Symbol>>,
    pub(crate) result: TyId,
    /// Its effects.
    pub(crate) row: TyId,
}

impl Callable {
    fn ty(&self) -> Ty {
        Ty::Function(Function {
            parameters: self.parameters.clone(),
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
        match self.callable(function, want) {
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

    /// Finds further mistakes in the arguments of a call that makes no sense.
    pub(crate) fn check_alone(&mut self, arguments: &[Argument]) {
        for argument in arguments {
            self.expr(argument.value, None);
        }
    }

    /// Finds out what is called. Returns the type of an error if it cannot be called.
    pub(crate) fn callable(
        &mut self,
        function: ExprId,
        want: Option<Want>,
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
        let ty = self.expr(function, None);
        let name = if let Expr::Local(local) = *content {
            Some(self.body.locals[local].name)
        } else if let Expr::Const(ItemId { name, .. }) | Expr::Field { name, .. } = *content {
            Some(name)
        } else {
            None
        };
        match self.unifier.get(ty).clone() {
            Ty::Function(function) => Ok(Callable {
                name,
                parameters: function.parameters,
                names: None,
                result: function.result,
                row: function.row,
            }),
            Ty::Error(_) => Err(ty),
            Ty::Variable(_) if self.unifier.kind(ty) == Some(VariableKind::Any) => {
                let message = "the type of this has to be known before it is called";
                Err(self.needs_type(SpecRule::TYP_41, node, message))
            }
            Ty::Variable(_)
            | Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Row(_)
            | Ty::Effect(..) => {
                let ty = self.writer().text(ty);
                let message = format!("this is `{ty}`, not a function");
                Err(self.fail(SpecRule::EXP_08, node, message))
            }
        }
    }

    /// The function that a name such as `add` or `Shape.area` stands for. Returns `None` if it
    /// stands for something else.
    fn declared_function(&mut self, id: ExprId, node: NodeId) -> Option<Result<Callable, TyId>> {
        let content = &self.body.expressions[id].content;
        if let Expr::Function(item) = *content {
            Some(self.function(id, item, node))
        } else if let Expr::Operation { effect, name } = *content {
            Some(self.operation(effect, name, node))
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
                FunctionOwner::Own => match self.created_by_self(None, node) {
                    Ok(created) => self.function_of_type(id, created.ty, name, node),
                    Err(error) => Err(self.poison(error)),
                },
            })
        } else {
            None
        }
    }

    pub(crate) fn needs_type(&mut self, rule: SpecRule, node: NodeId, message: &str) -> TyId {
        let report = Report::new(rule, self.place(node), message);
        let error = self.report(report.note("write down its type where it is declared"));
        self.poison(error)
    }

    fn creating(
        &mut self,
        function: ExprId,
        constructor: Constructor,
        want: Option<TyId>,
        node: NodeId,
    ) -> Result<Callable, TyId> {
        let instance = match self.instance(constructor, want, node) {
            Ok(instance) => instance,
            Err(error) => return Err(self.poison(error)),
        };
        self.found.created.insert(function, instance.creator);
        match instance.content {
            Content::Positional(parameters) => {
                let callable = Callable {
                    name: Some(instance.name),
                    parameters,
                    names: None,
                    result: instance.ty,
                    row: self.unifier.types.pure(),
                };
                let ty = self.unifier.types.add(callable.ty());
                self.record_expr(function, ty);
                Ok(callable)
            }
            Content::Nothing => {
                let name = self.text(instance.name);
                let message = format!("`{name}` contains nothing; leave out the parentheses");
                Err(self.fail(SpecRule::TYP_11, node, message))
            }
            Content::Labeled(fields) => Err(self.needs_fields(instance.name, &fields, node)),
        }
    }

    /// Reports `Order(...)` where `Order { ... }` is meant.
    pub(crate) fn needs_fields(
        &mut self,
        name: Symbol,
        fields: &[TypedField],
        node: NodeId,
    ) -> TyId {
        let names = fields
            .iter()
            .map(|field| format!("{}: ...", self.text(field.name)));
        let names: Vec<_> = names.collect();
        let name = self.text(name);
        let message = format!("the fields of `{name}` have names");
        let report = Report::new(SpecRule::TYP_11, self.place(node), message);
        let advice = format!("write `{name} {{ {} }}`", names.join(", "));
        let error = self.report(report.note(advice));
        self.poison(error)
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
        let arguments = self.fresh(signature, item.name, node);
        let source = Source::new(signature, &arguments);
        let types = Written::silent(self.context, item, &mut self.unifier.types, |written| {
            written::function_types(written, function, source)
        });
        let types = types.change(|ty| self.simplify(ty, node));
        self.fix_types(signature, &arguments, node);
        let used = Use {
            item,
            arguments,
            evidence: Box::default(),
            node,
        };
        self.record_function(id, used);
        let names = function.parameters.iter().map(|parameter| parameter.name);
        Ok(Callable {
            name: Some(item.name),
            parameters: types.parameters,
            names: Some(names.collect()),
            result: types.result,
            row: types.row,
        })
    }

    /// Matches arguments to parameters (skipping the first `call.taken` already bound), checks
    /// them, and returns the result type.
    pub(crate) fn finish_call(&mut self, call: Call<'_>, callable: &Callable) -> TyId {
        let Some(positions) = self.positions(call.id, callable, call.arguments, call.taken) else {
            self.check_alone(call.arguments);
            return callable.result;
        };
        self.use_result(callable, call.want);
        self.settle_associated_types();
        self.check_arguments(callable, call.arguments, &positions);
        self.found.arguments.insert(call.id, positions.into());
        self.perform(call.id, callable.row, callable.name);
        callable.result
    }

    /// What the result is used for can say what the type arguments are. If it does not fit, that is
    /// reported after the arguments.
    fn use_result(&mut self, callable: &Callable, want: Option<Want>) {
        if let Some(want) = want {
            let _fits = self.unifier.unify(callable.result, want.ty);
        }
    }

    /// Finds the parameter for each argument (EXP-08). The first `taken` parameters already have
    /// one. Returns `None` after an error.
    fn positions(
        &mut self,
        call: ExprId,
        callable: &Callable,
        arguments: &[Argument],
        taken: usize,
    ) -> Option<Vec<usize>> {
        let label = arguments.iter().find(|argument| argument.label.is_some());
        if let Some(label) = label
            && callable.names.is_none()
        {
            let message = "only functions that are declared with `fn` have names for arguments";
            self.fail(SpecRule::EXP_08, label.node, message);
            return None;
        }
        let mut positions = Vec::new();
        let mut is_complete = true;
        for (index, argument) in arguments.iter().enumerate() {
            let position = match argument.label {
                None => Some(index + taken),
                Some(label) => self.labeled(callable, label, argument.node),
            };
            let Some(position) = position else {
                is_complete = false;
                continue;
            };
            if position < taken || positions.contains(&position) {
                let names = callable.names.as_ref();
                let name = names.and_then(|names| names.get(position));
                let name = name.map_or(String::new(), |name| self.text(*name));
                let message = format!("`{name}` is given twice");
                self.fail(SpecRule::EXP_08, argument.node, message);
                is_complete = false;
            }
            positions.push(position);
        }
        if !is_complete {
            return None;
        }
        let expected = callable.parameters.len();
        if arguments.len() + taken > expected {
            let message = self.wrong_number(callable, arguments.len(), taken);
            let extra = arguments.get(expected.saturating_sub(taken));
            let node = extra.map_or(self.node(call), |argument| argument.node);
            self.fail(SpecRule::EXP_08, node, message);
            return None;
        }
        let missing: Vec<_> = (taken..expected)
            .filter(|position| !positions.contains(position))
            .collect();
        if missing.is_empty() {
            return Some(positions);
        }
        let message = self.wrong_number(callable, arguments.len(), taken);
        self.report_missing(call, callable, &missing, message);
        None
    }

    fn labeled(&mut self, callable: &Callable, label: Symbol, node: NodeId) -> Option<usize> {
        let text = self.text(label);
        let names = callable.names.as_deref().unwrap_or_default();
        let position = names.iter().position(|name| *name == label);
        if position.is_none() {
            let message = match callable.name {
                Some(name) => format!("`{}` has no parameter called `{text}`", self.text(name)),
                None => format!("there is no parameter called `{text}`"),
            };
            let report = Report::new(SpecRule::EXP_08, self.place(node), message);
            let names = names.iter().map(|name| self.text(*name));
            let report = asterion_resolve::did_you_mean(report, &text, names);
            self.report(report);
        }
        position
    }

    fn wrong_number(&self, callable: &Callable, found: usize, taken: usize) -> String {
        let name = match callable.name {
            Some(name) => format!("`{}`", self.text(name)),
            None => "this function".to_owned(),
        };
        let needed = count(callable.parameters.len().saturating_sub(taken), "argument");
        let found = if found == 0 {
            "none".to_owned()
        } else {
            found.to_string()
        };
        let besides = if taken == 0 {
            ""
        } else {
            " besides the value before the dot"
        };
        format!("{name} needs {needed}{besides}, but gets {found}")
    }

    fn report_missing(
        &mut self,
        call: ExprId,
        callable: &Callable,
        missing: &[usize],
        message: String,
    ) {
        let mut report = Report::new(SpecRule::EXP_08, self.place(self.node(call)), message);
        for position in missing {
            let names = callable.names.as_ref();
            let name = names.and_then(|names| names.get(*position));
            if let (Some(name), Some(ty)) = (name, callable.parameters.get(*position)) {
                let (name, ty) = (self.text(*name), self.writer().text(*ty));
                report = report.note(format!("`{name}: {ty}` is missing"));
            }
        }
        self.report(report);
    }

    fn check_arguments(&mut self, callable: &Callable, arguments: &[Argument], at: &[usize]) {
        // Closures come last, because the other arguments say what their parameters are (TYP-41).
        for are_closures in [false, true] {
            for (argument, position) in arguments.iter().zip(at) {
                let expr = &self.body.expressions[argument.value].content;
                if matches!(expr, Expr::Closure(_)) != are_closures {
                    continue;
                }
                let names = callable.names.as_ref();
                let because = Because::Argument {
                    function: callable.name,
                    parameter: names.and_then(|names| names.get(*position)).copied(),
                };
                let ty = callable.parameters.get(*position);
                let want = ty.map(|ty| Want { ty: *ty, because });
                self.expr(argument.value, want);
                self.settle_associated_types();
            }
        }
    }

    /// The type of a function, constant, or constructor that is not called.
    pub(crate) fn name(&mut self, id: ExprId, node: NodeId, want: Option<Want>) -> TyId {
        match self.declared_function(id, node) {
            Some(Ok(function)) => return self.unifier.types.add(function.ty()),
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

    fn uncalled(
        &mut self,
        id: ExprId,
        constructor: Constructor,
        want: Option<TyId>,
        node: NodeId,
    ) -> TyId {
        let instance = match self.instance(constructor, want, node) {
            Ok(instance) => instance,
            Err(error) => return self.poison(error),
        };
        self.found.created.insert(id, instance.creator);
        match instance.content {
            Content::Nothing => instance.ty,
            Content::Positional(parameters) => {
                let function = Function {
                    parameters,
                    result: instance.ty,
                    row: self.unifier.types.pure(),
                };
                self.unifier.types.add(Ty::Function(function))
            }
            Content::Labeled(fields) => self.needs_fields(instance.name, &fields, node),
        }
    }

    fn constant(&mut self, item: ItemId, node: NodeId) -> TyId {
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
