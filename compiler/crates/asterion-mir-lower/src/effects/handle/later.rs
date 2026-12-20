//! `handle` with a clause that goes on after `resume` (EFF-12).
//!
//! The code of such a `handle` runs as a closure on a fiber of the runtime library, a stack of its
//! own. Each operation of the `handle` calls a small function, its *stub*, which puts the fiber
//! aside with the call of the clause; the runtime library then calls the clause on the stack of the
//! `handle`. `resume(answer)` goes on with the fiber, and gives back the result of the `handle`
//! once its code ends or another clause gives it. A clause that ends without `resume` gives the
//! result of the `handle`, and the runtime library stops the code that waits on the fiber.

use asterion_abi::RuntimeFunction;
use asterion_core::{Clause, ExprId, Handler, Return, Ty, VariableId};

use crate::code::function::{Lowering, Valued};
use crate::effects::Exit;
use crate::effects::handle::clauses::{self, Mode};
use crate::effects::handle::leaving::{self, LeaveTarget, Left};
use crate::problem::{Feature, Lowered, Problem};
use crate::types::TypeScope;
use asterion_mir::Value;
use asterion_mir::{Class, Convention, Function, FunctionId, LocalId, Statement};

/// In a clause that can go on after `resume`: the fiber of its `handle`, and the type of the result
/// of the `handle`, which `resume` gives back.
#[derive(Debug, Clone)]
pub(crate) struct Resumed {
    pub(crate) fiber: LocalId,
    pub(crate) ty: Ty,
}

/// What the closure of the code of the `handle` gets from the function around it, after the fiber.
struct Captured<'code> {
    leaving: &'code [LeaveTarget],
    scope: &'code TypeScope,
    evidence: usize,
    free: &'code [VariableId],
    /// The fiber of the clause around the `handle`, whose `resume` the code can call.
    resumed: Option<&'code Resumed>,
}

impl Lowering<'_, '_> {
    /// `handle value { clauses }` whose code runs on a fiber.
    pub(crate) fn handle_later(
        &mut self,
        handlers: &[Handler],
        value: ExprId,
        on_return: Option<&Return>,
    ) -> Lowered<Valued> {
        let mut targets = leaving::leaves(self.body, value);
        if let Some(finish) = on_return {
            for target in leaving::leaves(self.body, finish.value) {
                if !targets.contains(&target) {
                    targets.push(target);
                }
            }
        }
        let free = self.free_of_code(handlers, value, on_return)?;
        let scope = self.scope.clone();
        let resumed = self.resumed.clone();
        let captured = Captured {
            leaving: &targets,
            scope: &scope,
            evidence: self.evidence.len(),
            free: &free,
            resumed: resumed.as_ref(),
        };
        let (code, ty) = self.code_function(value, on_return, &captured)?;
        let fiber = Value::Runtime(RuntimeFunction::FiberNew, Vec::new());
        let fiber = self.local_value("fiber", Class::Number, fiber)?;
        let ty = self.diverging_result(ty, handlers, fiber)?;
        for handler in handlers {
            self.later_handler(handler, fiber, &ty)?;
        }
        let mut fields = vec![fiber];
        let leaving = self.leaving_tokens(&targets)?;
        fields.extend(leaving.iter().map(|left| left.token));
        fields.extend(self.scope.captured());
        fields.extend(self.evidence.iter().copied());
        for variable in &free {
            fields.push(self.variable(*variable)?);
        }
        if let Some(resumed) = &resumed {
            fields.push(resumed.fiber);
        }
        let code = self.local_value("code", Class::Object, Value::Closure(code, fields))?;
        let outer = if let Some(handlers) = self.handlers {
            handlers
        } else {
            let empty = self.context.empty_variant(0)?;
            self.local_value("handlers", Class::Object, Value::Static(empty))?
        };
        let class = self.context.class(&ty, &self.scope)?;
        let result = self.local("result", class)?;
        let objects = self.holds_objects(&ty)?;
        let started = Value::Runtime(
            RuntimeFunction::FiberStart,
            vec![fiber, code, outer, objects],
        );
        self.emit(Statement::Let(result, started));
        let free = Value::Runtime(RuntimeFunction::FiberFree, vec![fiber]);
        self.local_value("freed", Class::Number, free)?;
        self.exits.push(Exit::Leave(leaving));
        let checked = self.check_stop();
        self.exits.pop();
        checked?;
        Ok(Valued { local: result, ty })
    }

    /// The type of the result of a `handle`, given the type of its code. If its code never ends,
    /// only its clauses give the result, and `resume` gives back the same type. Core has no types
    /// of expressions, so the clauses are lowered and thrown away until the type that `resume`
    /// has equals the type that they give.
    fn diverging_result(&mut self, code: Ty, handlers: &[Handler], fiber: LocalId) -> Lowered<Ty> {
        if code != Ty::Never {
            return Ok(code);
        }
        let mut guess = Ty::Never;
        for _ in 0..3 {
            let (_, found) = self.block(|this| this.clause_type(handlers, fiber, &guess))?;
            if found == guess && found != Ty::Never {
                return Ok(found);
            }
            guess = found;
        }
        Err(Problem::NotYet(Feature::ResumeLater))
    }

    /// The type that the first clause gives that does not stop, when `resume` gives `guess`.
    fn clause_type(&mut self, handlers: &[Handler], fiber: LocalId, guess: &Ty) -> Lowered<Ty> {
        let mut found = Ty::Never;
        for handler in handlers {
            let ty = self.later_handler(handler, fiber, guess)?;
            if found == Ty::Never {
                found = ty;
            }
        }
        Ok(found)
    }

    /// `resume(answer)` in a clause of a `handle` whose code runs on a fiber.
    pub(crate) fn resume_later(&mut self, answer: ExprId) -> Lowered<Valued> {
        let Resumed { fiber, ty } = self
            .resumed
            .clone()
            .ok_or(Problem::Broken("`resume` outside of a clause"))?;
        let answer = self.expression(answer)?;
        let objects = self.holds_objects(&answer.ty)?;
        let resumed = Value::Runtime(
            RuntimeFunction::FiberResume,
            vec![fiber, answer.local, objects],
        );
        let resumed = self.assign("resumed", ty, resumed)?;
        self.check_stop()?;
        Ok(resumed)
    }

    /// The variables from outside that the code of the `handle` and its `return` clause use,
    /// with the handlers of the `handle` itself.
    fn free_of_code(
        &self,
        handlers: &[Handler],
        value: ExprId,
        on_return: Option<&Return>,
    ) -> Lowered<Vec<VariableId>> {
        let mut free = self.free_variables(&[], value)?;
        let mut used = clauses::handler_variables(self.body, value);
        if let Some(finish) = on_return {
            free.extend(self.free_variables(&[finish.parameter], finish.value)?);
            used.extend(clauses::handler_variables(self.body, finish.value));
        }
        used.extend(handlers.iter().map(|handler| handler.variable));
        let own =
            |variable: &VariableId| handlers.iter().any(|handler| handler.variable == *variable);
        for variable in used {
            if self.has_variable(variable) || own(&variable) {
                free.push(variable);
            }
        }
        let mut unique = Vec::new();
        for variable in free {
            if !unique.contains(&variable) {
                unique.push(variable);
            }
        }
        Ok(unique)
    }

    /// Lowers the code of the `handle`, and its `return` clause, as a function that takes a
    /// closure and the handlers around the `handle`. Gives back the function and the type of the
    /// result of the `handle`.
    fn code_function(
        &mut self,
        value: ExprId,
        on_return: Option<&Return>,
        captured: &Captured<'_>,
    ) -> Lowered<(FunctionId, Ty)> {
        let id = self.context.reserve()?;
        let body = self.body;
        let mut inner = Lowering::new(self.context, body);
        let itself = inner.local("closure", Class::Object)?;
        let handlers = inner.local("handlers", Class::Number)?;
        inner.handlers = Some(handlers);
        inner.read_captured(itself, captured)?;
        let mut result = inner.expression(value)?;
        if let Some(Return {
            parameter,
            value: finish,
        }) = on_return
        {
            inner.bind_value(*parameter, result.local)?;
            result = inner.expression(*finish)?;
        }
        inner.emit(Statement::Return(result.local));
        let (code, locals) = inner.finish();
        self.context.define(
            id,
            Function {
                name: "handle code".to_owned(),
                convention: Convention::Code,
                parameters: vec![itself, handlers],
                locals,
                body: code,
            },
        )?;
        Ok((id, result.ty))
    }

    /// Reads what a closure of the code of a `handle` captured, after its fiber.
    fn read_captured(&mut self, itself: LocalId, captured: &Captured<'_>) -> Lowered<()> {
        let mut field = 2;
        let next = |this: &mut Self, name: &str, class: Class, field: &mut u32| {
            let local = this.local_value(name, class, Value::Field(itself, *field));
            *field += 1;
            local
        };
        for target in captured.leaving {
            let token = next(self, "token", Class::Number, &mut field)?;
            self.leaving.push(Left {
                target: *target,
                token,
            });
        }
        self.scope = self.read_scope(captured.scope, itself, &mut field)?;
        for _ in 0..captured.evidence {
            let evidence = next(self, "evidence", Class::Object, &mut field)?;
            self.evidence.push(evidence);
        }
        for variable in captured.free {
            let declared = &self.body.variables[*variable];
            let class = self.free_class(*variable)?;
            let local = next(self, &declared.name.clone(), class, &mut field)?;
            self.bind(*variable, local);
        }
        if let Some(resumed) = captured.resumed {
            let fiber = next(self, "fiber", Class::Number, &mut field)?;
            self.resumed = Some(Resumed {
                fiber,
                ty: resumed.ty.clone(),
            });
        }
        Ok(())
    }

    /// The object of a handler whose clauses run on the stack of the `handle`: a stub for each
    /// operation, in the order of the declaration.
    fn later_handler(&mut self, handler: &Handler, fiber: LocalId, ty: &Ty) -> Lowered<Ty> {
        let effect = &self.body.variables[handler.variable].ty;
        let Ty::Effect { id, .. } = effect else {
            return Err(Problem::Broken(
                "a handler of something that is not an effect",
            ));
        };
        let declaration = self.context.effect(*id)?;
        let mut fields = Vec::new();
        let mut given = Ty::Never;
        for operation in &declaration.operations {
            let clause = handler
                .clauses
                .iter()
                .find(|clause| clause.operation == operation.name);
            let clause = clause.ok_or(Problem::Broken("an operation without a clause"))?;
            let mode = Mode::Later(ty.clone());
            let (closure, value) = self.clause_closure(*id, clause, fiber, mode)?;
            if given == Ty::Never {
                given = value;
            }
            let own: Vec<Ty> = clause
                .type_parameters
                .iter()
                .cloned()
                .map(Ty::Parameter)
                .collect();
            let (_, answer) = self.context.operation(effect, &operation.name, &own)?;
            let texts = self
                .context
                .type_texts
                .of_operation(*id, &operation.name)
                .len();
            let stub = self.stub(clause, &answer, texts)?;
            let mut captured = vec![fiber, closure];
            captured.extend(self.scope.captured());
            fields.push(self.local_value("stub", Class::Object, Value::Closure(stub, captured))?);
        }
        let object = self.local_value("handler", Class::Object, Value::New { tag: 0, fields })?;
        self.bind(handler.variable, object);
        Ok(given)
    }

    /// The function that an operation calls: it puts the fiber aside with a request, an object
    /// with the closure of the clause and the arguments, and gives back the answer of the clause.
    /// The operation passes `texts` texts of its type parameters.
    fn stub(&mut self, clause: &Clause, answer: &Ty, texts: usize) -> Lowered<FunctionId> {
        let id = self.context.reserve()?;
        let body = self.body;
        let scope = self.scope.clone();
        let mut inner = Lowering::new(self.context, body);
        let own = &clause.type_parameters;
        let itself = inner.local("closure", Class::Object)?;
        let unused = inner.local("handlers", Class::Number)?;
        let fiber = inner.local_value("fiber", Class::Number, Value::Field(itself, 1))?;
        let closure = inner.local_value("clause", Class::Object, Value::Field(itself, 2))?;
        let mut field = 3;
        inner.scope = inner.read_scope(&scope, itself, &mut field)?;
        if texts + clause.evidence.len() + clause.parameters.len() > 7 {
            return Err(Problem::NotYet(Feature::ManyParameters));
        }
        let mut parameters = vec![itself, unused];
        let mut fields = vec![closure];
        if !own.is_empty() {
            let types = inner.local("types", Class::Number)?;
            inner.join_types(types, own)?;
            parameters.push(types);
            fields.push(types);
        }
        for _ in 0..texts {
            let text = inner.local("text", Class::Object)?;
            parameters.push(text);
            fields.push(text);
        }
        for _ in &clause.evidence {
            let evidence = inner.local("evidence", Class::Object)?;
            parameters.push(evidence);
            fields.push(evidence);
        }
        for parameter in &clause.parameters {
            let declared = &body.variables[*parameter];
            let local = inner.local_of(&declared.name, &declared.ty)?;
            parameters.push(local);
            fields.push(local);
        }
        let request = inner.local_value("request", Class::Object, Value::New { tag: 0, fields })?;
        let suspended = Value::Runtime(RuntimeFunction::FiberSuspend, vec![fiber, request]);
        let suspended = inner.assign("answer", answer.clone(), suspended)?;
        inner.check_stop()?;
        inner.emit(Statement::Return(suspended.local));
        let (code, locals) = inner.finish();
        self.context.define(
            id,
            Function {
                name: format!("operation {}", clause.operation),
                convention: Convention::Code,
                parameters,
                locals,
                body: code,
            },
        )?;
        Ok(id)
    }
}
