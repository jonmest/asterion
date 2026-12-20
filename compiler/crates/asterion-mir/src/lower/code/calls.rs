//! Lowers calls, functions as values, closures, and operations of effects. Evidence is in
//! `evidence`.
//!
//! A function of the program gets, in this order: a word with a bit for each type parameter that
//! says whether it stands for objects (if it has type parameters), the text of each type parameter
//! that the keys of its handlers need (see `effects/texts.rs`), the evidence for its needs, the
//! handlers of its effects (if it has effects), and its own parameters. A closure, and every
//! function as a value, gets itself, then handlers (zero if it has no effects), then its
//! parameters.

use asterion_core::{Effects, Expr, ExprId, Handler, Return, Ty, Used, VariableId};
use asterion_span::ItemId;

use crate::lower::code::function::{Lowering, Valued};
use crate::lower::effects::{self, Marked};
use crate::lower::types::{self, TypeScope, TypeText};
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{Class, Convention, Function, LocalId, Statement};
use crate::values::Value;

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
        let has_effects = !types::effects_of(&code.body.effects)?.is_empty();
        if has_effects {
            let marks = self.marks_for(used, &code.type_parameters, &code.body.effects)?;
            all.push(self.handlers_with(effects, marks)?);
        }
        for argument in arguments {
            all.push(self.expression(*argument)?.local);
        }
        let function = self.context.function(used.function)?;
        let ty = self.result_type(used)?;
        let given = self.give_turn_for(effects)?;
        let called = self.assign("called", ty, Value::Call(function, all))?;
        self.take_turn_after(given)?;
        if has_effects {
            self.check_stop()?;
        }
        self.came_back(called)
    }

    /// `x.f()` where `x` is of a type parameter: the function comes from the evidence.
    fn call_member(
        &mut self,
        used: &Used,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        let (_, position) = self.context.member(used.function)?;
        let hidden = self.member_hidden(used)?;
        let evidence = *hidden.first().ok_or(Problem::Broken("no evidence"))?;
        let position = u32::try_from(position).map_err(|_| Problem::Broken("many members"))?;
        let member = self.assign("member", Ty::Unit, Value::Field(evidence, position))?;
        let (declared, _) = self.context.member(used.function)?;
        let wanted = declared
            .functions
            .iter()
            .find(|wanted| wanted.id == used.function);
        let wanted = wanted.ok_or(Problem::Broken("a function of a trait that does not exist"))?;
        let marks = self.marks_for(used, &wanted.type_parameters, &wanted.effects)?;
        let mut all = vec![self.handlers_with(effects, marks)?];
        all.extend(hidden);
        for argument in arguments {
            all.push(self.expression(*argument)?.local);
        }
        let ty = self.result_type(used)?;
        let given = self.give_turn_for(effects)?;
        let called = self.assign("called", ty, Value::CallClosure(member.local, all))?;
        self.take_turn_after(given)?;
        self.check_stop_of(effects)?;
        self.came_back(called)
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
        let given = self.give_turn_for(effects)?;
        let called = self.assign("called", ty, Value::CallClosure(function.local, all))?;
        self.take_turn_after(given)?;
        self.check_stop_of(effects)?;
        self.came_back(called)
    }

    /// The type of the result of a call.
    fn result_type(&self, used: &Used) -> Lowered<Ty> {
        let signature = self.context.signature(used.function)?;
        self.called_type(&signature.result, used)
    }

    /// The arguments for the type parameters and the needs of a called function.
    pub(crate) fn hidden_arguments(
        &mut self,
        used: &Used,
        names: &[String],
    ) -> Lowered<Vec<LocalId>> {
        let mut hidden = Vec::new();
        if !names.is_empty() {
            let mut bits = Vec::new();
            for ty in &used.types {
                bits.push(self.context.type_bit(ty, &self.scope)?);
            }
            hidden.push(self.assign("types", Ty::Unit, Value::Types(bits))?.local);
        }
        for position in self.context.type_texts.of(used.function).to_vec() {
            let argument = self.type_argument((used.function, names), used, position)?;
            hidden.push(argument);
        }
        for position in self.context.type_texts.rows_of(used.function).to_vec() {
            let ty = used.types.get(position);
            let ty = ty.ok_or(Problem::Broken("a type argument is missing"))?;
            hidden.push(self.type_text(ty)?);
        }
        for evidence in &used.evidence {
            hidden.push(self.evidence(evidence)?);
        }
        Ok(hidden)
    }

    /// The text that a call of the function `called` with type parameters `names` passes for the
    /// type parameter at `position`: the text of a type, or the mark of a row variable.
    pub(crate) fn type_argument(
        &mut self,
        called: (ItemId, &[String]),
        used: &Used,
        position: usize,
    ) -> Lowered<LocalId> {
        let (function, names) = called;
        let ty = used.types.get(position);
        let ty = ty.ok_or(Problem::Broken("a type argument is missing"))?;
        let Ty::Row(_) = ty else {
            return self.type_text(ty);
        };
        let name = names.get(position);
        let name = name.ok_or(Problem::Broken("a type parameter is missing"))?;
        let texts = self.scope.texts.clone();
        effects::mark_argument(self, &texts, (function, name), ty)
    }

    /// A local with the text of a type, for the key of a handler.
    pub(crate) fn type_text(&mut self, ty: &Ty) -> Lowered<LocalId> {
        let scope = self.scope.clone();
        effects::text_of(self, ty, &scope)
    }

    /// The handlers for a call of a closure.
    pub(crate) fn handlers_or_zero(&mut self, effects: &Effects) -> Lowered<LocalId> {
        self.handlers_with(effects, Vec::new())
    }

    /// The handlers for a call. A row variable of the function can stand for no effects at all:
    /// then it gets an object without handlers.
    pub(crate) fn handlers_with(
        &mut self,
        effects: &Effects,
        marks: Vec<Marked>,
    ) -> Lowered<LocalId> {
        if types::effects_of(&effects.row)?.is_empty() && marks.is_empty() {
            let empty = self.context.empty_variant(0)?;
            return self.local_value("handlers", Class::Object, Value::Static(empty));
        }
        self.handlers_for(effects, marks)
    }

    /// Checks the stop signal of a call of a closure, if it has effects.
    pub(crate) fn check_stop_of(&mut self, effects: &Effects) -> Lowered<()> {
        if types::effects_of(&effects.row)?.is_empty() {
            return Ok(());
        }
        self.check_stop()
    }

    /// A function of the program as a value.
    pub(crate) fn function_value(&mut self, used: &Used) -> Lowered<Valued> {
        let signature = self.context.signature(used.function)?;
        let ty = Ty::Function {
            parameters: signature
                .parameters
                .iter()
                .map(|parameter| self.called_type(parameter, used))
                .collect::<Lowered<_>>()?,
            result: Box::new(self.result_type(used)?),
            effects: Box::new(Ty::Row(Box::new([]))),
        };
        if used.member.is_some() {
            return self.member_value(used, ty);
        }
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
    pub(crate) fn global(&mut self, item: ItemId) -> Lowered<Valued> {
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
        let mut captured = self.scope.captured();
        captured.extend(self.evidence.iter().copied());
        for variable in &free {
            captured.push(self.variable(*variable)?);
        }
        let id = self.context.reserve()?;
        let scope = self.scope.clone();
        let evidence = self.evidence.len();
        let needs = self.needs.clone();
        let body = self.body;
        let mut inner = Lowering::new(self.context, body);
        inner.needs = needs;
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
        self.scope = self.read_scope(scope, itself, &mut field)?;
        for _ in 0..evidence {
            let local = self.local("evidence", Class::Object)?;
            self.emit(Statement::Let(local, Value::Field(itself, field)));
            self.evidence.push(local);
            field += 1;
        }
        for variable in free {
            let declared = &self.body.variables[*variable];
            // A variable that can change is in a cell, which the closure captured.
            let local = if self.is_cell(*variable) {
                self.local(&declared.name, Class::Object)?
            } else {
                self.local_of(&declared.name, &declared.ty.clone())?
            };
            self.emit(Statement::Let(local, Value::Field(itself, field)));
            self.bind(*variable, local);
            field += 1;
        }
        let mut all = vec![itself, handlers];
        for parameter in parameters {
            let declared = &self.body.variables[*parameter];
            let local = self.local_of(&declared.name, &declared.ty.clone())?;
            all.push(local);
            self.bind_parameter(*parameter, local)?;
        }
        let result = self.expression(value)?;
        self.emit(Statement::Return(result.local));
        Ok((all, result.ty))
    }

    /// The type parameters of a closure or clause that captured those of `scope` from the field
    /// `field` of `itself` on, which it moves past them.
    pub(crate) fn read_scope(
        &mut self,
        scope: &TypeScope,
        itself: LocalId,
        field: &mut u32,
    ) -> Lowered<TypeScope> {
        let mut next = |this: &mut Self, name: &str, class: Class| -> Lowered<LocalId> {
            let local = this.local_value(name, class, Value::Field(itself, *field))?;
            *field += 1;
            Ok(local)
        };
        let bits = match scope.bits {
            Some(_) => Some(next(self, "types", Class::Number)?),
            None => None,
        };
        let mut texts = Vec::new();
        for text in &scope.texts {
            let local = next(self, "text", Class::Object)?;
            texts.push(TypeText {
                name: text.name.clone(),
                local,
            });
        }
        let mut rows = Vec::new();
        for text in &scope.rows {
            let local = next(self, "row", Class::Object)?;
            rows.push(TypeText {
                name: text.name.clone(),
                local,
            });
        }
        Ok(TypeScope {
            names: scope.names.clone(),
            bits,
            texts,
            rows,
        })
    }

    /// The variables from outside that the code of a closure uses.
    pub(crate) fn free_variables(
        &self,
        parameters: &[VariableId],
        value: ExprId,
    ) -> Lowered<Vec<VariableId>> {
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
            if self.body.variables[variable].is_mutable && !self.is_cell(variable) {
                return Err(Problem::NotYet(Feature::SharedVariable));
            }
            free.push(variable);
        }
        Ok(free)
    }
}

/// The code of a closure: the variables from outside that it uses, its parameters, and its result.
struct ClosureCode<'code> {
    free: &'code [VariableId],
    parameters: &'code [VariableId],
    value: ExprId,
}

/// Adds the variables that an expression uses or changes to `found`.
pub(crate) fn collect_variables(
    body: &asterion_core::Body,
    id: ExprId,
    found: &mut Vec<VariableId>,
) {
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
pub(crate) fn children(expression: &Expr) -> Vec<ExprId> {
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
