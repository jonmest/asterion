//! Lowers functions as values and closures: the variables that a closure takes from outside, and
//! the code that it runs.

use std::rc::Rc;

use asterion_core::{Expr, ExprId, Ty, Used, VariableId};
use asterion_span::ItemId;

use crate::code::children;
use crate::code::function::{Lowering, ValueWords, Valued};
use crate::effects;
use crate::problem::{Feature, Lowered, Problem};
use crate::types::{self, TypeScope, TypeText};
use asterion_mir::Value;
use asterion_mir::{Class, FunctionId, Holds, LocalId, Statement, Taken};

impl Lowering<'_, '_> {
    /// Notes what a local holds: a cell, which other code can change, or a handler.
    pub(crate) fn note(&mut self, LocalId(local): LocalId, holds: Holds) {
        let position = usize::try_from(local).ok();
        if let Some(local) = position.and_then(|position| self.locals.get_mut(position)) {
            local.holds = holds;
        }
    }

    /// Notes of which effect the handler is that a local holds, if it is that of a variable for one.
    pub(crate) fn mark_handler(&mut self, variable: VariableId, local: LocalId) -> Lowered<()> {
        let ty = &self.body.variables[variable].ty;
        if let Ty::Effect { .. } = ty {
            let effect = self.context.handled(ty)?;
            self.note(local, Holds::Handler(effect));
        }
        Ok(())
    }

    /// A new local for the handler of an effect.
    pub(crate) fn handler_local(&mut self, class: Class, effect: &Ty) -> Lowered<LocalId> {
        let local = self.local("handler", class)?;
        let effect = self.context.handled(effect)?;
        self.note(local, Holds::Handler(effect));
        Ok(local)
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
        let Ty::Function {
            parameters, result, ..
        } = &ty
        else {
            return Err(Problem::Broken("a function value without a type"));
        };
        for parameter in parameters.iter().chain([result.as_ref()]) {
            if let Some(key) = self.flat_words(parameter)? {
                return Err(Problem::DisabledFlat(Box::new(key)));
            }
        }
        if used.member.is_some() {
            return self.member_value(used, ty);
        }
        let Some(code) = self.context.code(used.function) else {
            return Err(Problem::NotYet(Feature::ForeignCode));
        };
        let mut hidden = self.hidden_arguments(used, &code.type_parameters)?;
        let adapter = self.context.adapter(used.function, hidden.len())?;
        hidden.extend(self.captured_keys(used)?);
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
        let made = self.closure_code(parameters, effects, value)?;
        self.assign("closure", made.ty, Value::Closure(made.code, made.captured))
    }

    /// The function for a closure, before there is a value of it.
    pub(super) fn closure_code(
        &mut self,
        parameters: &[VariableId],
        effects: &Ty,
        value: ExprId,
    ) -> Lowered<MadeClosure> {
        let free = self.free_variables(parameters, value)?;
        let mut captured = self.scope.captured();
        captured.extend(self.evidence.iter().copied());
        for variable in &free {
            captured.push(self.variable(*variable)?);
        }
        let own = self.looked_up_first(effects, value)?;
        let id = self.context.reserve()?;
        let scope = self.scope.clone();
        let evidence = self.evidence.len();
        let needs = self.needs.clone();
        let body = self.body;
        let mut inner = Lowering::inside(self.context, body, Rc::clone(&self.cells));
        inner.needs = needs;
        inner.start = body.places.of_code(value).map(|(place, _)| place);
        let (all, result) = inner.closure_body(
            &scope,
            evidence,
            &ClosureCode {
                free: &free,
                parameters,
                own: &own,
                value,
            },
        )?;
        inner.finish(id, "closure".to_owned(), all)?;
        let id = if own.is_empty() {
            id
        } else {
            self.closure_entry(id, parameters, &own, &result)?
        };
        let parameter_types = parameters
            .iter()
            .map(|parameter| self.body.variables[*parameter].ty.clone());
        let ty = Ty::Function {
            parameters: parameter_types.collect(),
            result: Box::new(result),
            effects: Box::new(effects.clone()),
        };
        Ok(MadeClosure {
            code: id,
            captured,
            ty,
        })
    }

    /// The effects whose handlers a closure looks up when it is called, before its own code runs: those that it needs.
    /// A debugger shows the calls as they are written, so there the code looks them up.
    fn looked_up_first(&self, effects: &Ty, value: ExprId) -> Lowered<Vec<Ty>> {
        let mut needed = Vec::new();
        if self.context.naming.is_some() {
            return Ok(needed);
        }
        for effect in types::effects_of(effects)? {
            if effects::can_go_on(self.context.core, effect)
                && effects::uses(self.body, value, effect)?
            {
                needed.push(effect.clone());
            }
        }
        Ok(needed)
    }

    /// The function that callers of a closure call, if its code gets handlers as arguments: it looks them up, and calls
    /// the function `code` with them. It is small, so where the closure is known it comes to the call (decision 0109).
    /// Then the handlers are known as well, and nothing is looked up.
    fn closure_entry(
        &mut self,
        code: FunctionId,
        parameters: &[VariableId],
        own: &[Ty],
        result: &Ty,
    ) -> Lowered<FunctionId> {
        let id = self.context.reserve()?;
        let scope = self.scope.clone();
        let mut inner = Lowering::inside(self.context, self.body, Rc::clone(&self.cells));
        let itself = inner.local("closure", Class::Object)?;
        let handlers = inner.local("handlers", Class::Number)?;
        inner.scope = inner.read_scope(&scope, itself, &mut 1)?;
        let mut all = vec![itself, handlers];
        for parameter in parameters {
            let declared = &inner.body.variables[*parameter];
            all.push(inner.local_of(&declared.name, &declared.ty)?);
        }
        let mut arguments = vec![itself, handlers];
        for effect in own {
            let key = inner.type_text(effect)?;
            arguments.push(effects::look_up(&mut inner, effect, handlers, key)?);
        }
        arguments.extend(all.iter().skip(2).copied());
        let called = Value::Call(code, arguments, Taken::NOTHING);
        let result = inner.assign("result", result.clone(), called)?;
        inner.check_stop()?;
        inner.emit(Statement::Return(result.local()?));
        inner.finish(id, "closure".to_owned(), all)?;
        Ok(id)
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
            own,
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
                self.local("cell", Class::Object)?
            } else {
                self.local_of(&declared.name, &declared.ty.clone())?
            };
            self.emit(Statement::Let(local, Value::Field(itself, field)));
            self.bind(*variable, local);
            field += 1;
        }
        let mut all = vec![itself, handlers];
        for effect in own {
            let own = effects::borrowed(self, effect)?;
            all.push(own.local);
            self.own.add(own);
        }
        for parameter in parameters {
            let declared = &self.body.variables[*parameter];
            let ty = declared.ty.clone();
            if let Some(key) = self.flat_words(&ty)? {
                return Err(Problem::DisabledFlat(Box::new(key)));
            }
            let local = self.local_of(&declared.name, &ty)?;
            all.push(local);
            self.bind_parameter(*parameter, ValueWords::one(local))?;
        }
        self.setup_handlers_done();
        let result = self.expression(value)?;
        self.emit(Statement::Return(result.local()?));
        self.gives = Some(result.ty.clone());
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
            fixed: scope.fixed.clone(),
            sources: Vec::new(),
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

/// A closure whose code is lowered.
pub(super) struct MadeClosure {
    pub(super) code: FunctionId,
    /// What it gets from outside.
    captured: Vec<LocalId>,
    pub(super) ty: Ty,
}

/// The code of a closure: the variables from outside that it uses, its parameters, and its result.
struct ClosureCode<'code> {
    free: &'code [VariableId],
    parameters: &'code [VariableId],
    /// The effects whose handlers it gets as arguments.
    own: &'code [Ty],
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
            left.extend(children::children(expression));
        }
    }
}
