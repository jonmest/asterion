//! `handle` with the clauses that the program writes (EFF-11).
//!
//! Each clause is a closure, which the handler object holds, and an operation calls it where it
//! happens. A clause that ends with `resume(answer)` gives back the answer, so the operation is a
//! plain call (EFF-15). A clause that ends without `resume` stops the handled code: it gives back
//! its value with the token of the `handle` as the stop signal (EFF-13, ARC-26). A `handle` with a
//! clause that does something after `resume` runs its code on a fiber (`later`); its clauses are
//! closures as well, with the fiber in place of the token.

use asterion_abi::HANDLERS;
use asterion_core::{Body, Clause, Expr, ExprId, Handler, Return, Ty, VariableId};
use asterion_span::ItemId;

use crate::code::children;
use crate::code::function::{HandlersMark, Lowering, Valued};
use crate::effects::Resumed;
use crate::effects::exits::{Exit, Handled};
use crate::problem::{Feature, Lowered, Problem};
use crate::types::{TypeScope, TypeText};
use asterion_mir::{Class, Convention, Function, LocalId, Statement};
use asterion_mir::{TypeBit, Value};

/// Where an expression is in a clause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Position {
    /// Its value is the value of the clause.
    Last,
    /// Something happens after it.
    Inside,
}

/// How the clauses of a `handle` give back their value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The clause runs where the operation happens, and stops the code if it does not resume. Its
    /// `handle` may have a turn (EFF-33).
    Now { turn: Option<LocalId> },
    /// The clause runs on the stack of its `handle`, whose code runs on a fiber, and `resume`
    /// goes on with the fiber. The `handle` gives values of this type.
    Later(Ty),
}

/// What a clause closure gets from the code around its `handle`.
struct Outside<'clause> {
    /// The type parameters of the function.
    scope: &'clause TypeScope,
    /// The trait of each evidence object that the function has.
    needs: &'clause [ItemId],
    /// How many evidence objects the function has.
    evidence: usize,
    /// The handlers of the function, which the clause uses for its own operations, and whether
    /// they have a mark of the function's own row variable.
    handlers: Option<HandlersMark>,
    /// The variables from outside that the clause uses: values, cells, and handlers.
    free: &'clause [VariableId],
    /// How the clause gives back its value.
    mode: Mode,
    /// The positions of the type parameters of the operation whose text the clause gets.
    texts: &'clause [usize],
}

impl Lowering<'_, '_> {
    /// `handle value { clauses }`, with an optional `return` clause. `result` is the type of the
    /// whole `handle`.
    pub(crate) fn handle_expression(
        &mut self,
        handlers: &[Handler],
        value: ExprId,
        on_return: Option<&Return>,
        result: &Ty,
    ) -> Lowered<Valued> {
        if is_later(self.body, handlers) {
            return self.handle_later(handlers, value, on_return, result);
        }
        let token = self.local_value("token", Class::Number, Value::Token(Class::Number))?;
        let turn = self.turn_for(handlers, value)?;
        let mut stopped = Ty::Never;
        for handler in handlers {
            let ty = self.handler_object(handler, token, turn)?;
            if stopped == Ty::Never {
                stopped = ty;
            }
        }
        // The clauses stop the code with values of their type, which is known only now.
        let class = self.context.class(&stopped, &self.scope)?;
        self.change_token(token, class)?;
        let result = self.local("result", Class::Number)?;
        self.emit(Statement::Declare(result));
        let label = self.label();
        self.exits.push(Exit::Handle(Handled {
            token,
            result,
            label,
        }));
        let lowered = self.block(|this| {
            let mut value = this.expression(value)?;
            this.exits.pop();
            if let Some(Return {
                parameter,
                value: finish,
            }) = on_return
            {
                this.bind_value(*parameter, value.local)?;
                value = this.expression(*finish)?;
            }
            this.emit(Statement::Set(result, value.local));
            Ok(value.ty)
        });
        let (code, ty) = lowered?;
        self.emit(Statement::Labeled(label, code));
        let ty = if ty == Ty::Never { stopped } else { ty };
        let class = self.context.class(&ty, &self.scope)?;
        let place = usize::try_from(result.0).ok();
        let place = place.and_then(|place| self.locals.get_mut(place));
        place.ok_or(Problem::Broken("no result"))?.class = class;
        Ok(Valued { local: result, ty })
    }

    /// `resume(answer)` at the end of a clause: the clause gives back the answer.
    pub(crate) fn resume(&mut self, answer: ExprId) -> Lowered<Valued> {
        if self.resumed.is_some() {
            return self.resume_later(answer);
        }
        let answer = self.expression(answer)?;
        self.give_turn()?;
        self.emit(Statement::Return(answer.local));
        self.never()
    }

    /// The object of a handler, with a closure for each operation in the order of the declaration,
    /// for the variable of the handler. Gives back the type of the value of its clauses.
    fn handler_object(
        &mut self,
        handler: &Handler,
        token: LocalId,
        turn: Option<LocalId>,
    ) -> Lowered<Ty> {
        let Ty::Effect { id, .. } = &self.body.variables[handler.variable].ty else {
            return Err(Problem::Broken(
                "a handler of something that is not an effect",
            ));
        };
        let declaration = self.context.effect(*id)?;
        let mut fields = Vec::new();
        let mut stopped = Ty::Never;
        for operation in &declaration.operations {
            let clause = handler
                .clauses
                .iter()
                .find(|clause| clause.operation == operation.name);
            let clause = clause.ok_or(Problem::Broken("an operation without a clause"))?;
            let (closure, ty) = self.clause_closure(*id, clause, token, Mode::Now { turn })?;
            fields.push(closure);
            if stopped == Ty::Never {
                stopped = ty;
            }
        }
        // Those that its clauses use, so that a task that gets the handler gets them too.
        fields.extend(self.handlers);
        let object = self.local_value(
            "handler",
            Class::Object,
            Value::New {
                tag: HANDLERS,
                fields,
            },
        )?;
        self.bind(handler.variable, object);
        Ok(stopped)
    }

    /// The closure of a clause of an operation of `effect`, and the type of its value. Its first
    /// field is the token of the `handle`, or its fiber.
    pub(crate) fn clause_closure(
        &mut self,
        effect: ItemId,
        clause: &Clause,
        token: LocalId,
        mode: Mode,
    ) -> Lowered<(LocalId, Ty)> {
        let texts = self
            .context
            .type_texts
            .of_operation(effect, &clause.operation);
        let texts = texts.to_vec();
        let hidden = usize::from(!clause.type_parameters.is_empty()) + clause.evidence.len();
        let hidden = hidden + texts.len();
        if hidden + clause.parameters.len() > 8 {
            return Err(Problem::NotYet(Feature::ManyParameters));
        }
        let is_now = matches!(mode, Mode::Now { .. });
        if is_now && resumes_later(self.body, clause.value, Position::Last) {
            return Err(Problem::NotYet(Feature::ResumeLater));
        }
        let mut free = self.free_variables(&clause.parameters, clause.value)?;
        for variable in handler_variables(self.body, clause.value) {
            if self.has_variable(variable) && !free.contains(&variable) {
                free.push(variable);
            }
        }
        let mut captured = vec![token];
        captured.extend(self.handlers);
        captured.extend(self.scope.captured());
        captured.extend(self.evidence.iter().copied());
        for variable in &free {
            captured.push(self.variable(*variable)?);
        }
        if let Mode::Now { turn: Some(turn) } = mode {
            captured.push(turn);
        }
        let id = self.context.reserve()?;
        let scope = self.scope.clone();
        let needs = self.needs.clone();
        let outside = Outside {
            scope: &scope,
            needs: &needs,
            evidence: self.evidence.len(),
            handlers: self.handlers.map(|_| self.marked_handlers),
            free: &free,
            mode,
            texts: &texts,
        };
        let body = self.body;
        let mut inner = Lowering::new(self.context, body);
        let (parameters, ty) = inner.clause_body(clause, &outside)?;
        let (code, locals) = inner.finish();
        let function = Function {
            name: format!("clause {}", clause.operation),
            convention: Convention::Code,
            parameters,
            locals,
            body: code,
        };
        self.context.define(id, function)?;
        let closure = self.local_value("clause", Class::Object, Value::Closure(id, captured))?;
        Ok((closure, ty))
    }

    /// Lowers the code of a clause in a new function, and gives back its parameters and the type
    /// of its value.
    fn clause_body(
        &mut self,
        clause: &Clause,
        outside: &Outside<'_>,
    ) -> Lowered<(Vec<LocalId>, Ty)> {
        let itself = self.local("closure", Class::Object)?;
        let unused = self.local("handlers", Class::Number)?;
        let mut field = 1;
        let next = |this: &mut Self, name: &str, class: Class, field: &mut u32| {
            let local = this.local_value(name, class, Value::Field(itself, *field));
            *field += 1;
            local
        };
        let token = next(self, "token", Class::Number, &mut field)?;
        self.keep_later(token, &outside.mode);
        if let Some(marked) = outside.handlers {
            self.handlers = Some(next(self, "handlers", Class::Number, &mut field)?);
            self.marked_handlers = marked;
        }
        self.scope = self.read_scope(outside.scope, itself, &mut field)?;
        for _ in 0..outside.evidence {
            let evidence = next(self, "evidence", Class::Object, &mut field)?;
            self.evidence.push(evidence);
        }
        for variable in outside.free {
            let declared = &self.body.variables[*variable];
            let class = self.free_class(*variable)?;
            let name = if self.is_cell(*variable) {
                "cell".to_owned()
            } else {
                declared.name.clone()
            };
            let local = next(self, &name, class, &mut field)?;
            self.bind(*variable, local);
        }
        self.needs = outside.needs.to_vec();
        let mut all = vec![itself, unused];
        all.extend(self.clause_hidden(clause, outside.texts)?);
        for parameter in &clause.parameters {
            let declared = &self.body.variables[*parameter];
            let local = self.local_of(&declared.name, &declared.ty.clone())?;
            all.push(local);
            self.bind_value(*parameter, local)?;
        }
        if let Mode::Now { turn: Some(_) } = outside.mode {
            self.turn = Some(next(self, "turn", Class::Object, &mut field)?);
            self.take_turn()?;
        }
        self.setup_handlers_done();
        let value = self.expression(clause.value)?;
        match outside.mode {
            Mode::Now { .. } => {
                self.give_turn()?;
                self.emit(Statement::Unwind {
                    value: value.local,
                    signal: token,
                });
            }
            Mode::Later(_) => self.emit(Statement::Return(value.local)),
        }
        Ok((all, value.ty))
    }

    /// Remembers the fiber of a clause that goes on after `resume`.
    fn keep_later(&mut self, token: LocalId, mode: &Mode) {
        if let Mode::Later(ty) = mode {
            self.resumed = Some(Resumed {
                fiber: token,
                ty: ty.clone(),
            });
        }
    }

    /// The parameters that a clause of an operation with type parameters gets after the handlers
    /// (EFF-02): a word with a bit for each of them, the texts of those at the positions `texts`,
    /// and the evidence for their bounds. The type parameters join those of the function around
    /// the `handle`, which the clause has captured with the bits after its own.
    fn clause_hidden(&mut self, clause: &Clause, texts: &[usize]) -> Lowered<Vec<LocalId>> {
        let mut hidden = Vec::new();
        if !clause.type_parameters.is_empty() {
            let own = self.local("types", Class::Number)?;
            hidden.push(own);
            self.join_types(own, &clause.type_parameters)?;
        }
        for position in texts {
            let name = clause.type_parameters.get(*position);
            let name = name.ok_or(Problem::Broken(
                "a type parameter of an operation is missing",
            ))?;
            let local = self.local("text", Class::Object)?;
            hidden.push(local);
            self.scope.texts.push(TypeText {
                name: name.clone(),
                local,
            });
        }
        for (position, of) in clause.evidence.iter().zip(&clause.traits) {
            let local = self.local("evidence", Class::Object)?;
            hidden.push(local);
            while self.evidence.len() < *position {
                self.evidence.push(local);
                self.needs.push(*of);
            }
            if self.evidence.len() == *position {
                self.evidence.push(local);
                self.needs.push(*of);
            } else if let (Some(place), Some(trait_of)) = (
                self.evidence.get_mut(*position),
                self.needs.get_mut(*position),
            ) {
                *place = local;
                *trait_of = *of;
            }
        }
        self.widen_clause(clause)?;
        Ok(hidden)
    }

    /// Adds type parameters, whose bits are in the word `own`, to the scope. The chosen types
    /// stay after all of the parameters.
    pub(crate) fn join_types(&mut self, own: LocalId, names: &[String]) -> Lowered<()> {
        let outer = self.scope.names.parameters.len();
        let chosen = self.scope.names.chosen.len();
        let from = |types: Option<LocalId>, count: usize, first: usize| -> Lowered<Vec<TypeBit>> {
            let mut bits = Vec::new();
            for bit in first..first + count {
                let types = types.ok_or(Problem::Broken("bits are missing"))?;
                let bit = u32::try_from(bit).map_err(|_| Problem::Broken("many"))?;
                bits.push(TypeBit::From { types, bit });
            }
            Ok(bits)
        };
        let mut all = from(self.scope.bits, outer, 0)?;
        all.extend(from(Some(own), names.len(), 0)?);
        all.extend(from(self.scope.bits, chosen, outer)?);
        if all.len() > 64 {
            return Err(Problem::NotYet(Feature::LargeObject));
        }
        let wide = self.local_value("types", Class::Number, Value::Types(all))?;
        self.scope.bits = Some(wide);
        self.scope.names.parameters.extend(names.iter().cloned());
        Ok(())
    }

    /// The class of the local that holds a variable from outside in a clause: a cell or a handler
    /// is an object.
    pub(crate) fn free_class(&self, variable: VariableId) -> Lowered<Class> {
        let declared = &self.body.variables[variable];
        if self.is_cell(variable) || matches!(declared.ty, Ty::Effect { .. }) {
            return Ok(Class::Object);
        }
        self.context.class(&declared.ty, &self.scope)
    }
}

/// Whether a clause of these handlers calls `resume` and then does something more.
pub(crate) fn is_later(body: &Body, handlers: &[Handler]) -> bool {
    let mut clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
    clauses.any(|clause| resumes_later(body, clause.value, Position::Last))
}

/// Whether a clause calls `resume` and then does something more.
fn resumes_later(body: &Body, id: ExprId, position: Position) -> bool {
    let expression = &body.expressions[id];
    let later = |inside: ExprId, position: Position| resumes_later(body, inside, position);
    if let Expr::Resume(answer) = expression {
        return position == Position::Inside || later(*answer, Position::Inside);
    }
    if let Expr::Block { steps, value } = expression {
        let deferred = steps
            .iter()
            .any(|step| matches!(body.expressions[step.value], Expr::Defer(_)));
        let last = if deferred { Position::Inside } else { position };
        return steps.iter().any(|step| later(step.value, Position::Inside)) || later(*value, last);
    }
    if let Expr::Match { value, arms } = expression {
        let mut inside = arms.iter().filter_map(|arm| arm.condition).chain([*value]);
        return inside.any(|inside| later(inside, Position::Inside))
            || arms.iter().any(|arm| later(arm.value, position));
    }
    // A closure cannot `resume`, and the clauses of another `handle` resume their own code.
    if let Expr::Closure { .. } = expression {
        return false;
    }
    if let Expr::Handle {
        value, on_return, ..
    } = expression
    {
        let mut inside = on_return.iter().map(|finish| finish.value).chain([*value]);
        return inside.any(|inside| later(inside, Position::Inside));
    }
    let mut inside = children::children(expression).into_iter();
    inside.any(|inside| later(inside, Position::Inside))
}

/// The variables of handlers that the calls and operations of an expression use, outside of
/// closures, whose handlers come from where they are called.
pub(crate) fn handler_variables(body: &Body, id: ExprId) -> Vec<VariableId> {
    let mut found = Vec::new();
    let mut left = vec![id];
    while let Some(id) = left.pop() {
        let expression = &body.expressions[id];
        if let Expr::Closure { .. } = expression {
            continue;
        }
        if let Expr::Call { effects, .. }
        | Expr::Apply { effects, .. }
        | Expr::BuiltIn { effects, .. }
        | Expr::Perform { effects, .. } = expression
        {
            found.extend(effects.handlers.iter().copied());
        }
        left.extend(children::children(expression));
    }
    found
}
