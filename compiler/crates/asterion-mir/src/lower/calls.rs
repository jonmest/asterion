//! Lowers calls, functions as values, closures, evidence, and operations of effects.
//!
//! A function of the program gets, in this order: a word with a bit for each type parameter that
//! says whether it stands for objects (if it has type parameters), the evidence for its needs, the
//! handlers of its effects (if it has effects), and its own parameters. A closure, and every
//! function as a value, gets itself, then handlers (zero if it has no effects), then its
//! parameters.

use asterion_core::{Effects, Evidence, Expr, ExprId, Handler, Return, Ty, Used, VariableId};

use crate::lower::context::Context;
use crate::lower::function::{Lowering, Valued};
use crate::lower::types::{self, TypeScope};
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{Class, Convention, Function, LocalId, Statement, Value};

impl Lowering<'_, '_> {
    /// `f(a, b)`
    pub(crate) fn call(
        &mut self,
        used: &Used,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        if used.member.is_some() {
            return self.call_member(used, arguments, effects);
        }
        let Some(code) = self.context.code(used.function) else {
            return Err(Problem::NotYet(Feature::ForeignCode));
        };
        let mut all = self.hidden_arguments(used, &code.type_parameters)?;
        if !types::effects_of(&code.body.effects)?.is_empty() {
            // A row variable of the function can stand for no effects at all.
            all.push(self.handlers_or_zero(effects)?);
        }
        for argument in arguments {
            all.push(self.expression(*argument)?.local);
        }
        let function = self.context.function(used.function)?;
        let ty = self.result_type(used)?;
        self.assign("called", ty, Value::Call(function, all))
    }

    /// `x.f()` where `x` is of a type parameter: the function comes from the evidence.
    fn call_member(
        &mut self,
        used: &Used,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        let (traited, position) = self.context.member(used.function)?;
        let wanted = traited
            .functions
            .get(position)
            .ok_or(Problem::Broken("no member"))?;
        if wanted.type_parameters.len() > 1 || wanted.needs.len() > 1 {
            return Err(Problem::NotYet(Feature::GenericTraitFunction));
        }
        let evidence = used
            .evidence
            .first()
            .ok_or(Problem::Broken("a member without evidence"))?;
        let evidence = self.evidence(evidence)?;
        let position = u32::try_from(position).map_err(|_| Problem::Broken("many members"))?;
        let member = self.assign("member", Ty::Unit, Value::Field(evidence, position))?;
        let mut all = vec![self.handlers_or_zero(effects)?];
        for argument in arguments {
            all.push(self.expression(*argument)?.local);
        }
        let ty = self.result_type(used)?;
        self.assign("called", ty, Value::CallClosure(member.local, all))
    }

    /// `f(a)` where `f` is a value.
    pub(crate) fn apply(
        &mut self,
        function: ExprId,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        let function = self.expression(function)?;
        let Ty::Function { result, .. } = &function.ty else {
            return Err(Problem::Broken("a call of a value that is not a function"));
        };
        let ty = (**result).clone();
        let mut all = vec![self.handlers_or_zero(effects)?];
        for argument in arguments {
            all.push(self.expression(*argument)?.local);
        }
        self.assign("called", ty, Value::CallClosure(function.local, all))
    }

    /// The type of the result of a call.
    fn result_type(&self, used: &Used) -> Lowered<Ty> {
        let signature = self.context.signature(used.function)?;
        Ok(types::substitute(
            &signature.result,
            &signature.type_parameters,
            &used.types,
        ))
    }

    /// The arguments for the type parameters and the needs of a called function.
    fn hidden_arguments(&mut self, used: &Used, names: &[String]) -> Lowered<Vec<LocalId>> {
        let mut hidden = Vec::new();
        if !names.is_empty() {
            let mut bits = Vec::new();
            for ty in &used.types {
                bits.push(self.context.type_bit(ty, &self.scope)?);
            }
            hidden.push(self.assign("types", Ty::Unit, Value::Types(bits))?.local);
        }
        for evidence in &used.evidence {
            hidden.push(self.evidence(evidence)?);
        }
        Ok(hidden)
    }

    /// The handlers for a call with these effects: those that the function got.
    fn handlers_for(&mut self, effects: &Effects) -> Lowered<LocalId> {
        if !effects.handlers.is_empty() {
            return Err(Problem::NotYet(Feature::Handlers));
        }
        self.handlers.ok_or(Problem::Broken(
            "a call with effects in a function without them",
        ))
    }

    /// The handlers for a call of a closure: those that the function got, or zero.
    fn handlers_or_zero(&mut self, effects: &Effects) -> Lowered<LocalId> {
        if types::effects_of(&effects.row)?.is_empty() {
            return Ok(self.number(Ty::Unit, 0)?.local);
        }
        self.handlers_for(effects)
    }

    /// The object that says how a type implements a trait.
    pub(crate) fn evidence(&mut self, evidence: &Evidence) -> Lowered<LocalId> {
        match evidence {
            Evidence::Parameter { position, path } => {
                if path.len() > 1 {
                    return Err(Problem::NotYet(Feature::RequiredTrait));
                }
                let found = self.evidence.get(*position).copied();
                found.ok_or(Problem::Broken("evidence that the function does not get"))
            }
            Evidence::Implementation {
                id,
                types,
                evidence,
            } => {
                if !types.is_empty() || !evidence.is_empty() {
                    return Err(Problem::NotYet(Feature::GenericImplementation));
                }
                let object = self.context.static_evidence(*id)?;
                Ok(self
                    .assign("evidence", Ty::Unit, Value::Static(object))?
                    .local)
            }
            Evidence::Own => Err(Problem::NotYet(Feature::GenericImplementation)),
        }
    }

    /// A function of the program as a value.
    pub(crate) fn function_value(&mut self, used: &Used) -> Lowered<Valued> {
        if used.member.is_some() {
            return Err(Problem::NotYet(Feature::GenericTraitFunction));
        }
        let signature = self.context.signature(used.function)?;
        let ty = Ty::Function {
            parameters: signature
                .parameters
                .iter()
                .map(|parameter| {
                    types::substitute(parameter, &signature.type_parameters, &used.types)
                })
                .collect(),
            result: Box::new(self.result_type(used)?),
            effects: Box::new(Ty::Row(Box::new([]))),
        };
        let Some(code) = self.context.code(used.function) else {
            return Err(Problem::NotYet(Feature::ForeignCode));
        };
        let hidden = self.hidden_arguments(used, &code.type_parameters)?;
        let adapter = self.context.adapter(used.function, hidden.len())?;
        if hidden.is_empty() {
            let object = self.context.static_closure(adapter)?;
            return self.assign("function", ty, Value::Static(object));
        }
        self.assign("function", ty, Value::Closure(adapter, hidden))
    }

    /// A value outside of functions.
    pub(crate) fn global(&mut self, item: asterion_span::ItemId) -> Lowered<Valued> {
        let global = self.context.global(item)?;
        let ty = self.context.signature(item)?.result.clone();
        self.assign("value", ty, Value::Global(global))
    }

    /// `fn(x) x + y`: a new function that gets the values it uses from outside in its first
    /// parameter.
    pub(crate) fn closure(
        &mut self,
        parameters: &[VariableId],
        effects: &Ty,
        value: ExprId,
    ) -> Lowered<Valued> {
        let free = self.free_variables(parameters, value)?;
        let mut captured = Vec::new();
        if let Some(bits) = self.scope.bits {
            captured.push(bits);
        }
        captured.extend(self.evidence.iter().copied());
        for variable in &free {
            captured.push(self.variable(*variable)?);
        }
        let id = self.context.reserve()?;
        let scope = self.scope.clone();
        let evidence = self.evidence.len();
        let body = self.body;
        let mut inner = Lowering::new(self.context, body);
        let (all, result) = inner.closure_body(
            &scope,
            evidence,
            &ClosureCode {
                free: &free,
                parameters,
                value,
            },
        )?;
        let (code, locals) = inner.finish();
        let function = Function {
            name: "closure".to_owned(),
            convention: Convention::Code,
            parameters: all,
            locals,
            body: code,
        };
        self.context.define(id, function)?;
        let parameter_types = parameters
            .iter()
            .map(|parameter| self.body.variables[*parameter].ty.clone());
        let ty = Ty::Function {
            parameters: parameter_types.collect(),
            result: Box::new(result),
            effects: Box::new(effects.clone()),
        };
        self.assign("closure", ty, Value::Closure(id, captured))
    }

    /// Lowers the code of a closure in a new function, and gives back its parameters and the
    /// type of its result.
    fn closure_body(
        &mut self,
        scope: &TypeScope,
        evidence: usize,
        code: &ClosureCode<'_>,
    ) -> Lowered<(Vec<LocalId>, Ty)> {
        let ClosureCode {
            free,
            parameters,
            value,
        } = *code;
        let itself = self.local("closure", Class::Object)?;
        let handlers = self.local("handlers", Class::Number)?;
        self.handlers = Some(handlers);
        let mut field = 1;
        if scope.bits.is_some() {
            let bits = self.local("types", Class::Number)?;
            self.emit(Statement::Let(bits, Value::Field(itself, field)));
            field += 1;
            self.scope = TypeScope {
                names: scope.names.clone(),
                bits: Some(bits),
            };
        }
        for _ in 0..evidence {
            let local = self.local("evidence", Class::Object)?;
            self.emit(Statement::Let(local, Value::Field(itself, field)));
            self.evidence.push(local);
            field += 1;
        }
        for variable in free {
            let declared = &self.body.variables[*variable];
            let local = self.local_of(&declared.name, &declared.ty.clone())?;
            self.emit(Statement::Let(local, Value::Field(itself, field)));
            self.bind(*variable, local);
            field += 1;
        }
        let mut all = vec![itself, handlers];
        for parameter in parameters {
            let declared = &self.body.variables[*parameter];
            let local = self.local_of(&declared.name, &declared.ty.clone())?;
            self.bind(*parameter, local);
            all.push(local);
        }
        let result = self.expression(value)?;
        self.emit(Statement::Return(result.local));
        Ok((all, result.ty))
    }

    /// The variables from outside that the code of a closure uses.
    fn free_variables(&self, parameters: &[VariableId], value: ExprId) -> Lowered<Vec<VariableId>> {
        let mut used = Vec::new();
        collect_variables(self.body, value, &mut used);
        let mut free = Vec::new();
        for variable in used {
            if parameters.contains(&variable) || free.contains(&variable) {
                continue;
            }
            if !self.has_variable(variable) {
                continue;
            }
            if self.body.variables[variable].is_mutable {
                return Err(Problem::NotYet(Feature::SharedVariable));
            }
            free.push(variable);
        }
        Ok(free)
    }

    /// `Effect.operation(a)`: asks the handler of the effect, which the function got.
    pub(crate) fn perform(&mut self, id: ExprId) -> Lowered<Valued> {
        let body = self.body;
        let Expr::Perform {
            operation,
            types: own_types,
            arguments,
            effects,
            ..
        } = &body.expressions[id]
        else {
            return Err(Problem::Broken("an operation that is not one"));
        };
        let [effect] = types::effects_of(&effects.row)? else {
            return Err(Problem::Broken("an operation of more than one effect"));
        };
        let Ty::Effect {
            id: effect_id,
            arguments: effect_types,
            ..
        } = effect
        else {
            return Err(Problem::Broken(
                "an operation of something that is not an effect",
            ));
        };
        let declaration = self.context.effect(*effect_id)?;
        let position = declaration
            .operations
            .iter()
            .position(|other| other.name == *operation);
        let position = position.ok_or(Problem::Broken("an operation that does not exist"))?;
        let declared = declaration
            .operations
            .get(position)
            .ok_or(Problem::Broken("none"))?;
        let mut names = declaration.type_parameters.clone();
        names.extend(declared.type_parameters.iter().cloned());
        let mut all_types: Vec<Ty> = effect_types.to_vec();
        all_types.extend(own_types.iter().cloned());
        let ty = types::substitute(&declared.result, &names, &all_types);
        Context::check_operation(effect, operation)?;
        let handlers = self.handlers_for(effects)?;
        let key = self.context.effect_key(effect)?;
        let key = self.assign("key", Ty::Unit, Value::Static(key))?;
        let handler = self.assign(
            "handler",
            Ty::String,
            Value::Runtime(
                asterion_abi::RuntimeFunction::Handler,
                vec![handlers, key.local],
            ),
        )?;
        let position = u32::try_from(position).map_err(|_| Problem::Broken("many operations"))?;
        let clause = self.assign("clause", Ty::Unit, Value::Field(handler.local, position))?;
        let mut all = vec![self.number(Ty::Unit, 0)?.local];
        for argument in arguments {
            all.push(self.expression(*argument)?.local);
        }
        self.assign("answer", ty, Value::CallClosure(clause.local, all))
    }
}

/// The code of a closure: the variables from outside that it uses, its parameters, and its result.
struct ClosureCode<'code> {
    free: &'code [VariableId],
    parameters: &'code [VariableId],
    value: ExprId,
}

/// Adds the variables that an expression uses or changes to `found`.
fn collect_variables(body: &asterion_core::Body, id: ExprId, found: &mut Vec<VariableId>) {
    let mut left = vec![id];
    while let Some(id) = left.pop() {
        let expression = &body.expressions[id];
        if let Expr::Variable(variable) = expression {
            found.push(*variable);
        } else if let Expr::Assign { variable, value } = expression {
            found.push(*variable);
            left.push(*value);
        } else {
            left.extend(children(expression));
        }
    }
}

/// The expressions directly inside an expression.
fn children(expression: &Expr) -> Vec<ExprId> {
    let mut all = Vec::new();
    match expression {
        Expr::Literal(_)
        | Expr::Variable(_)
        | Expr::Function(_)
        | Expr::Value(_)
        | Expr::Break(_)
        | Expr::Continue(_) => {}
        Expr::Block { steps, value } => {
            all.extend(steps.iter().map(|step| step.value));
            all.push(*value);
        }
        Expr::Match { value, arms } => {
            all.push(*value);
            all.extend(
                arms.iter()
                    .flat_map(|arm| arm.condition.into_iter().chain([arm.value])),
            );
        }
        Expr::Call { arguments, .. }
        | Expr::BuiltIn { arguments, .. }
        | Expr::Perform { arguments, .. } => all.extend(arguments.iter().copied()),
        Expr::Apply {
            function,
            arguments,
            ..
        } => all.extend([*function].into_iter().chain(arguments.iter().copied())),
        Expr::Closure { value, .. }
        | Expr::Wrap { value, .. }
        | Expr::Element { value, .. }
        | Expr::Field { value, .. }
        | Expr::Text { value, .. }
        | Expr::Resume(value)
        | Expr::Defer(value)
        | Expr::Try { value, .. }
        | Expr::Assign { value, .. }
        | Expr::Return(value)
        | Expr::Panic(value)
        | Expr::Not(value) => all.push(*value),
        Expr::Loop { body, .. } => all.push(*body),
        Expr::Negate { operand, .. } => all.push(*operand),
        Expr::Tuple(parts) | Expr::Join(parts) => all.extend(parts.iter().copied()),
        Expr::Array { elements, .. } => all.extend(elements.iter().copied()),
        Expr::List { elements, rest, .. } => {
            all.extend(elements.iter().copied());
            all.extend(*rest);
        }
        Expr::Create { fields, .. } => all.extend(fields.iter().map(|field| field.value)),
        Expr::Arithmetic { left, right, .. } | Expr::Compare { left, right, .. } => {
            all.push(*left);
            all.push(*right);
        }
        Expr::Handle {
            handlers,
            value,
            on_return,
        } => handled(handlers, *value, on_return.as_ref(), &mut all),
    }
    all
}

/// Adds the code of a `Handle`, its clauses, and its `return` clause to `all`.
fn handled(handlers: &[Handler], value: ExprId, on_return: Option<&Return>, all: &mut Vec<ExprId>) {
    all.push(value);
    let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
    all.extend(clauses.map(|clause| clause.value));
    all.extend(on_return.map(|on_return| on_return.value));
}
