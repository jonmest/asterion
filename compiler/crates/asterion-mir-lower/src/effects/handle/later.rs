//! `handle` with a clause that goes on after `resume` (EFF-12).
//!
//! Such a clause waits until the code of the `handle` ended. Mostly it runs where the operation happens up to its
//! `resume`, and puts what is left of it into a list, which the runtime library works through at the end (`rest`).
//! That is as fast as another clause, and needs no stack. If `resume` is inside of another `handle` in the clause, a
//! stop signal can still end that one, and its token is a place on the stack. Then the clause itself waits, and the
//! code of its `handle` has another stack. A debugger, which shows the variables of a function, sees clauses like this.
//!
//! The code of such a `handle` runs as a closure on a fiber of the runtime library, a stack of its
//! own. Each operation of the `handle` calls a small function, its *stub*, which puts the fiber
//! aside with the call of the clause; the runtime library then calls the clause on the stack of the
//! `handle`. `resume(answer)` goes on with the fiber, and gives back the result of the `handle`
//! once its code ends or another clause gives it. A clause that ends without `resume` gives the
//! result of the `handle`, and the runtime library stops the code that waits on the fiber.

use std::rc::Rc;

use asterion_abi::{HANDLERS, RuntimeFunction};
use asterion_core::{Clause, ExprId, Handler, Return, Ty, VariableId};
use asterion_span::ItemId;

use crate::code::function::{Lowering, Valued};
use crate::effects::handle::clauses::{self, Mode};
use crate::effects::handle::leaving::{self, LeaveTarget, Left};
use crate::effects::{Exit, OwnHandler};
use crate::problem::{Feature, Lowered, Problem};
use crate::types::TypeScope;
use asterion_mir::Value;
use asterion_mir::{Class, FunctionId, LocalId, Statement};

/// Where a clause waits that goes on after `resume`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Waits {
    /// What is left of it, in the list of its `handle`.
    InList,
    /// The clause itself, while the code of its `handle` runs on a fiber.
    OnStack,
}

impl Waits {
    /// What makes the fiber or the list of a `handle`, runs its code, and frees the fiber or the list.
    fn functions(self) -> [RuntimeFunction; 3] {
        use RuntimeFunction::{FiberFree, FiberNew, FiberStart, RestsFree, RestsNew, RestsRun};
        match self {
            Waits::InList => [RestsNew, RestsRun, RestsFree],
            Waits::OnStack => [FiberNew, FiberStart, FiberFree],
        }
    }
}

/// In a clause that can go on after `resume`: the fiber or the list of its `handle`, and the type of the result
/// of the `handle`, which `resume` gives back.
#[derive(Debug, Clone)]
pub(crate) struct Resumed {
    pub(crate) fiber: LocalId,
    pub(crate) ty: Ty,
    pub(crate) waits: Waits,
    /// The operation of the clause, such as `Ask.ask`, for a message.
    pub(crate) operation: String,
}

/// What the closure of the code of the `handle` gets from the function around it, after the fiber.
struct Captured<'code> {
    leaving: &'code [LeaveTarget],
    scope: &'code TypeScope,
    /// The trait of each evidence object that the function has.
    needs: &'code [ItemId],
    free: &'code [VariableId],
    /// The handlers of the function that the code uses, beside those in the object.
    own: &'code [OwnHandler],
    /// The fiber of the clause around the `handle`, whose `resume` the code can call.
    resumed: Option<&'code Resumed>,
}

impl Lowering<'_, '_> {
    /// `handle value { clauses }` with a clause that goes on after `resume`.
    pub(crate) fn handle_later(
        &mut self,
        handlers: &[Handler],
        value: ExprId,
        on_return: Option<&Return>,
        ty: &Ty,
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
        let (scope, needs) = (self.scope.clone(), self.needs.clone());
        let resumed = self.resumed.clone();
        let mut handled = vec![value];
        handled.extend(on_return.map(|on_return| on_return.value));
        let own = self.handlers_used_in(&handled)?;
        let captured = Captured {
            leaving: &targets,
            scope: &scope,
            needs: &needs,
            free: &free,
            own: &own,
            resumed: resumed.as_ref(),
        };
        let code = self.code_function(value, on_return, &captured)?;
        let waits = self.where_clauses_wait(handlers);
        let [new, run, free] = waits.functions();
        let fiber = Value::Runtime(new, Vec::new());
        let fiber = self.local_value("fiber", Class::Number, fiber)?;
        for handler in handlers {
            match waits {
                Waits::InList => {
                    self.handler_object(handler, fiber, &Mode::Later(ty.clone(), waits))?
                }
                Waits::OnStack => self.later_handler(handler, fiber, ty)?,
            };
        }
        let leaving = self.leaving_tokens(&targets)?;
        let fields = self.captured_by_code(fiber, &leaving, &captured)?;
        let code = self.local_value("code", Class::Object, Value::Closure(code, fields))?;
        let outer = if let Some(handlers) = self.handlers {
            handlers
        } else {
            let empty = self.context.empty_variant(0)?;
            self.local_value("handlers", Class::Object, Value::Static(empty))?
        };
        let class = self.context.class(ty, &self.scope)?;
        let result = self.local("result", class)?;
        let objects = self.holds_objects(ty)?;
        let started = Value::Runtime(run, vec![fiber, code, outer, objects]);
        self.emit(Statement::Let(result, started));
        let free = Value::Runtime(free, vec![fiber]);
        self.local_value("freed", Class::Number, free)?;
        self.exits.push(Exit::Leave(leaving));
        let checked = self.check_stop();
        self.exits.pop();
        checked?;
        self.valued_one(result, ty.clone())
    }

    /// What the closure of the code of the `handle` captures, in the order in which `read_captured` reads it.
    fn captured_by_code(
        &self,
        fiber: LocalId,
        leaving: &[Left],
        captured: &Captured<'_>,
    ) -> Lowered<Vec<LocalId>> {
        let mut fields = vec![fiber];
        fields.extend(leaving.iter().map(|left| left.token));
        fields.extend(captured.scope.captured());
        fields.extend(self.evidence.iter().copied());
        for variable in captured.free {
            fields.push(self.variable(*variable)?);
        }
        fields.extend(captured.own.iter().map(|own| own.local));
        fields.extend(captured.resumed.map(|resumed| resumed.fiber));
        Ok(fields)
    }

    /// Where the clauses of these handlers wait after `resume`.
    fn where_clauses_wait(&self, handlers: &[Handler]) -> Waits {
        let is_shown = self.context.naming.is_some();
        if is_shown || asterion_core::resumes_inside_handle(self.body, handlers) {
            Waits::OnStack
        } else {
            Waits::InList
        }
    }

    /// `resume(answer)` in a clause that goes on after it.
    pub(crate) fn resume_later(&mut self, answer: ExprId) -> Lowered<Valued> {
        let Resumed {
            fiber,
            ty,
            waits,
            operation,
        } = self
            .resumed
            .clone()
            .ok_or(Problem::Broken("`resume` outside of a clause"))?;
        let answer = self.expression(answer)?;
        if waits == Waits::InList {
            // `rest` takes the clause apart here, and gives both calls what they get.
            let operation = self.context.text(&operation)?;
            let operation =
                self.local_value("operation", Class::Object, Value::Static(operation))?;
            let arguments = vec![fiber, operation, answer.local()?];
            let added = Value::Runtime(RuntimeFunction::RestsAdd, arguments);
            self.local_value("added", Class::Number, added)?;
            let resumed = Value::Runtime(RuntimeFunction::Rested, vec![answer.local()?]);
            let resumed = self.assign("resumed", ty, resumed)?;
            self.check_stop()?;
            return Ok(resumed);
        }
        let objects = self.holds_objects(&answer.ty)?;
        let resumed = Value::Runtime(
            RuntimeFunction::FiberResume,
            vec![fiber, answer.local()?, objects],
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
    /// closure and the handlers around the `handle`.
    fn code_function(
        &mut self,
        value: ExprId,
        on_return: Option<&Return>,
        captured: &Captured<'_>,
    ) -> Lowered<FunctionId> {
        let id = self.context.reserve()?;
        let body = self.body;
        let mut inner = Lowering::inside(self.context, body, Rc::clone(&self.cells));
        let itself = inner.local("closure", Class::Object)?;
        let handlers = inner.local("handlers", Class::Number)?;
        inner.start = body.places.of_code(value).map(|(place, _)| place);
        inner.handlers = Some(handlers);
        inner.marked_handlers = self.marked_handlers;
        inner.read_captured(itself, captured)?;
        inner.setup_handlers_done();
        let mut result = inner.expression(value)?;
        if let Some(Return {
            parameter,
            value: finish,
        }) = on_return
        {
            if let Some(key) = inner.flat_words(&result.ty)? {
                return Err(Problem::DisabledFlat(Box::new(key)));
            }
            let local = result.local()?;
            let bound = Valued::one(local, result.ty.clone());
            inner.bind_value(*parameter, &bound)?;
            result = inner.expression(*finish)?;
        }
        inner.emit(Statement::Return(result.local()?));
        inner.finish(id, "handle code".to_owned(), vec![itself, handlers])?;
        Ok(id)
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
        for _ in captured.needs {
            let evidence = next(self, "evidence", Class::Object, &mut field)?;
            self.evidence.push(evidence);
        }
        self.needs = captured.needs.to_vec();
        for variable in captured.free {
            let declared = &self.body.variables[*variable];
            let class = self.free_class(*variable)?;
            let name = if self.is_cell(*variable) {
                "cell".to_owned()
            } else {
                declared.name.clone()
            };
            let local = next(self, &name, class, &mut field)?;
            self.mark_handler(*variable, local)?;
            self.bind(*variable, local);
        }
        self.read_handlers(captured.own, itself, &mut field)?;
        if let Some(resumed) = captured.resumed {
            let fiber = next(self, "fiber", Class::Number, &mut field)?;
            self.resumed = Some(Resumed {
                fiber,
                ..resumed.clone()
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
            let mode = Mode::Later(ty.clone(), Waits::OnStack);
            let (closure, value) = self.clause_closure(*id, clause, fiber, &mode)?;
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
        fields.extend(self.kept_handlers(handler)?);
        let effect = &self.body.variables[handler.variable].ty;
        let object = self.handler_local(Class::Object, effect)?;
        let tag = HANDLERS;
        self.emit(Statement::Let(object, Value::New { tag, fields }));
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
        let mut inner = Lowering::inside(self.context, body, Rc::clone(&self.cells));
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
        inner.emit(Statement::Return(suspended.local()?));
        inner.finish(id, format!("operation {}", clause.operation), parameters)?;
        Ok(id)
    }
}
