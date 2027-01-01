//! `handle` with the clauses that the program writes (EFF-11).
//!
//! Each clause is a closure, which the handler object holds, and an operation calls it where it
//! happens. A clause that ends with `resume(answer)` gives back the answer, so the operation is a
//! plain call (EFF-15). A clause that ends without `resume` stops the handled code: it gives back
//! its value with the token of the `handle` as the stop signal (EFF-13, ARC-26). A `handle` with a
//! clause that does something after `resume` runs its code on a fiber (`later`); its clauses are
//! closures as well, with the fiber in place of the token.

use std::ops::Range;
use std::rc::Rc;

use asterion_abi::HANDLERS;
use asterion_core::{Body, Clause, Expr, ExprId, Handler, Return, Ty, VariableId};
use asterion_span::ItemId;

use crate::code::children;
use crate::code::function::{HandlersMark, Lowering, Valued};
use crate::effects::exits::{Exit, Handled};
use crate::effects::handle::later::Waits;
use crate::effects::handle::rest;
use crate::effects::{OwnHandler, Resumed};
use crate::problem::{Feature, Lowered, Problem};
use crate::types::{TypeScope, TypeText};
use asterion_mir::{Class, FunctionId, LocalId, Statement};
use asterion_mir::{TypeBit, Value};

/// How the clauses of a `handle` give back their value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The clause runs where the operation happens, and stops the code if it does not resume. Its
    /// `handle` may have a turn (EFF-33).
    Now { turn: Option<LocalId> },
    /// A clause of the `handle` goes on after `resume`, and waits here for that. The `handle` gives values of this
    /// type.
    Later(Ty, Waits),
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
    /// The handlers of the function that the clause uses, beside those in the object.
    own: &'clause [OwnHandler],
    /// How the clause gives back its value.
    mode: Mode,
    /// The operation of the clause, as code calls it.
    operation: &'clause str,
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
        if asterion_core::goes_on_after_resume(self.body, handlers) {
            return self.handle_later(handlers, value, on_return, result);
        }
        let token = self.local_value("token", Class::Number, Value::Token(Class::Number))?;
        let turn = self.turn_for(handlers, value)?;
        let mut stopped = Ty::Never;
        for handler in handlers {
            let ty = self.handler_object(handler, token, &Mode::Now { turn })?;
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
                if let Some(key) = this.flat_words(&value.ty)? {
                    return Err(Problem::DisabledFlat(Box::new(key)));
                }
                let local = value.local()?;
                let bound = Valued::one(local, value.ty.clone());
                this.bind_value(*parameter, &bound)?;
                value = this.expression(*finish)?;
            }
            this.emit(Statement::Set(result, value.local()?));
            Ok(value.ty)
        });
        let (code, ty) = lowered?;
        self.emit(Statement::Labeled(label, code));
        let ty = if ty == Ty::Never { stopped } else { ty };
        let class = self.context.class(&ty, &self.scope)?;
        let place = usize::try_from(result.0).ok();
        let place = place.and_then(|place| self.locals.get_mut(place));
        place.ok_or(Problem::Broken("no result"))?.class = class;
        self.valued_one(result, ty)
    }

    /// `resume(answer)` at the end of a clause: the clause gives back the answer.
    pub(crate) fn resume(&mut self, answer: ExprId) -> Lowered<Valued> {
        if self.resumed.is_some() {
            return self.resume_later(answer);
        }
        let answer = self.expression(answer)?;
        self.give_turn()?;
        self.emit(Statement::Return(answer.local()?));
        self.never()
    }

    /// The object of a handler, with a closure for each operation in the order of the declaration,
    /// for the variable of the handler. Gives back the type of the value of its clauses.
    pub(super) fn handler_object(
        &mut self,
        handler: &Handler,
        token: LocalId,
        mode: &Mode,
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
            let (closure, ty) = self.clause_closure(*id, clause, token, mode)?;
            fields.push(closure);
            if stopped == Ty::Never {
                stopped = ty;
            }
        }
        fields.extend(self.kept_handlers(handler)?);
        let effect = &self.body.variables[handler.variable].ty;
        let object = self.handler_local(Class::Object, effect)?;
        let tag = HANDLERS;
        self.emit(Statement::Let(object, Value::New { tag, fields }));
        self.bind(handler.variable, object);
        Ok(stopped)
    }

    /// What a handler has behind its clauses: the handlers that these use, so that a task that gets the handler gets
    /// them too.
    pub(crate) fn kept_handlers(&self, handler: &Handler) -> Lowered<Vec<LocalId>> {
        let clauses: Vec<ExprId> = handler.clauses.iter().map(|clause| clause.value).collect();
        let own = self.handlers_used_in(&clauses)?;
        let own = own.into_iter().map(|own| own.local);
        Ok(self.handlers.into_iter().chain(own).collect())
    }

    /// The closure of a clause of an operation of `effect`, and the type of its value. Its first
    /// field is the token of the `handle`, or its fiber.
    pub(crate) fn clause_closure(
        &mut self,
        effect: ItemId,
        clause: &Clause,
        token: LocalId,
        mode: &Mode,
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
        if is_now && clause.goes_on_after_resume(self.body) {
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
        let own = self.handlers_used_in(&[clause.value])?;
        captured.extend(own.iter().map(|own| own.local));
        if let Mode::Now { turn: Some(turn) } = mode {
            captured.push(*turn);
        }
        let id = self.context.reserve()?;
        let operation = format!("{}.{}", self.context.effect(effect)?.name, clause.operation);
        let scope = self.scope.clone();
        let needs = self.needs.clone();
        let outside = Outside {
            scope: &scope,
            needs: &needs,
            evidence: self.evidence.len(),
            handlers: self.handlers.map(|_| self.marked_handlers),
            free: &free,
            own: &own,
            mode: mode.clone(),
            operation: &operation,
            texts: &texts,
        };
        let body = self.body;
        let mut inner = Lowering::inside(self.context, body, Rc::clone(&self.cells));
        inner.start = body.places.of_code(clause.value).map(|(place, _)| place);
        let (parameters, ty) = inner.clause_body(clause, &outside)?;
        let name = format!("clause {}", clause.operation);
        match mode {
            Mode::Later(_, Waits::InList) => inner.finish_apart(id, name, parameters)?,
            Mode::Later(_, Waits::OnStack) | Mode::Now { .. } => {
                inner.finish(id, name, parameters)?;
            }
        }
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
        self.keep_later(token, &outside.mode, outside.operation);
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
            self.mark_handler(*variable, local)?;
            self.bind(*variable, local);
        }
        self.read_handlers(outside.own, itself, &mut field)?;
        self.needs = outside.needs.to_vec();
        let mut all = vec![itself, unused];
        all.extend(self.clause_hidden(clause, outside.texts)?);
        self.clause_parameters(clause, &mut all)?;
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
                    value: value.local()?,
                    signal: token,
                });
            }
            Mode::Later(..) => self.emit(Statement::Return(value.local()?)),
        }
        Ok((all, value.ty))
    }

    /// Adds the parameters of a clause to the list of its parameters.
    fn clause_parameters(&mut self, clause: &Clause, all: &mut Vec<LocalId>) -> Lowered<()> {
        for parameter in &clause.parameters {
            let declared = &self.body.variables[*parameter];
            let ty = declared.ty.clone();
            if let Some(key) = self.flat_words(&ty)? {
                return Err(Problem::DisabledFlat(Box::new(key)));
            }
            let local = self.local_of(&declared.name, &ty)?;
            all.push(local);
            let value = Valued::one(local, ty);
            self.bind_value(*parameter, &value)?;
        }
        Ok(())
    }

    /// Adds a clause to the program that waits in the list of its `handle` after `resume`.
    fn finish_apart(
        mut self,
        id: FunctionId,
        name: String,
        parameters: Vec<LocalId>,
    ) -> Lowered<()> {
        let list = self.resumed.take().map(|resumed| resumed.fiber);
        let list = list.ok_or(Problem::Broken("a clause without the list of its `handle`"))?;
        let (context, clause) = self.finished(name, parameters)?;
        rest::define(context, id, clause, list)
    }

    /// Remembers the fiber of a clause that goes on after `resume`.
    fn keep_later(&mut self, token: LocalId, mode: &Mode, operation: &str) {
        if let Mode::Later(ty, waits) = mode {
            self.resumed = Some(Resumed {
                fiber: token,
                ty: ty.clone(),
                waits: *waits,
                operation: operation.to_owned(),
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
        let bits = |scope: &TypeScope, positions: Range<usize>| -> Lowered<Vec<TypeBit>> {
            positions.map(|position| scope.bit(position)).collect()
        };
        let new = TypeScope {
            bits: Some(own),
            ..TypeScope::default()
        };
        let mut all = bits(&self.scope, 0..outer)?;
        all.extend(bits(&new, 0..names.len())?);
        all.extend(bits(&self.scope, outer..outer + chosen)?);
        self.scope.sources.clone_from(&all);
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
