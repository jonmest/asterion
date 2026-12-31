//! The handlers that calls and operations get, operations, and what catches a failure.
//!
//! The handlers of a call are an object with a key and a handler for each effect, and a handler is
//! an object with a closure for each operation, in the order of the declaration. A closure of a
//! clause gives back the answer of the operation with the stop signal zero, or the result of its
//! `handle` with the token of the `handle` as the stop signal (ARC-26).

use asterion_abi::RuntimeFunction;
use asterion_core::{Definition, Effects, Evidence, Expr, ExprId, Ty, VariableId};
use asterion_mir::{Holds, Taken};

use crate::code::function::{Lowering, Valued};
use crate::context::Context;
use crate::effects::exits::{Exit, Handled};
use crate::problem::{Lowered, Problem};
use crate::types;
use asterion_mir::Value;
use asterion_mir::{Block, Class, Convention, Function, FunctionId, Local, LocalId, Statement};

impl Lowering<'_, '_> {
    /// The handler of one effect of a call or an operation.
    pub(crate) fn handler_of(&mut self, effects: &Effects, effect: &Ty) -> Lowered<LocalId> {
        let body = self.body;
        let mut caught = effects.handlers.iter();
        if let Some(variable) = caught.find(|variable| body.variables[**variable].ty == *effect) {
            return self.variable(*variable);
        }
        if effect.never_fails() {
            let nothing = self.context.empty_variant(0)?;
            return self.empty_handlers(nothing);
        }
        let handlers = self.handlers.ok_or(Problem::Broken(
            "an operation in a function without handlers",
        ))?;
        let key = self.type_text(effect)?;
        let found = Value::Runtime(RuntimeFunction::Handler, vec![handlers, key]);
        let local = self.handler_local(Class::Object, effect)?;
        self.emit(Statement::Let(local, found));
        Ok(local)
    }

    /// A new local of a class with a value.
    pub(crate) fn local_value(
        &mut self,
        name: &str,
        class: Class,
        value: Value,
    ) -> Lowered<LocalId> {
        let local = self.local(name, class)?;
        self.emit(Statement::Let(local, value));
        Ok(local)
    }

    /// `Effect.operation(a)`: calls the clause of the handler of the effect.
    pub(crate) fn perform(&mut self, id: ExprId) -> Lowered<Valued> {
        let body = self.body;
        let Expr::Perform {
            operation,
            types: own_types,
            evidence,
            arguments,
            effects,
        } = &body.expressions[id]
        else {
            return Err(Problem::Broken("an operation that is not one"));
        };
        let [effect] = types::effects_of(&effects.row)? else {
            return Err(Problem::Broken("an operation of more than one effect"));
        };
        let (position, ty) = self.context.operation(effect, operation, own_types)?;
        if self.context.is_system(effect) {
            Context::check_operation(effect, operation)?;
        }
        let handler = self.handler_of(effects, effect)?;
        let clause = self.local_value("clause", Class::Object, Value::Field(handler, position))?;
        let mut all = vec![self.number(Ty::Unit, 0)?.local];
        let Ty::Effect { id, .. } = effect else {
            return Err(Problem::Broken(
                "an operation of something that is not an effect",
            ));
        };
        let texts = self
            .context
            .type_texts
            .of_operation(*id, operation)
            .to_vec();
        all.extend(self.operation_hidden(own_types, &texts, evidence)?);
        for argument in arguments {
            all.push(self.expression(*argument)?.local);
        }
        let answer = self.assign("answer", ty, Value::CallClosure(clause, all))?;
        self.check_operation_stop(clause)?;
        self.came_back(answer)
    }

    /// What a clause of an operation with type parameters gets before the arguments: a word with a
    /// bit for each type parameter of the operation, the texts of those at the positions `texts`,
    /// then the evidence for its bounds in their order (EFF-02). An operation without type
    /// parameters has none.
    fn operation_hidden(
        &mut self,
        own: &[Ty],
        texts: &[usize],
        evidence: &[Evidence],
    ) -> Lowered<Vec<LocalId>> {
        let mut hidden = Vec::new();
        if !own.is_empty() {
            let mut bits = Vec::new();
            for ty in own {
                bits.push(self.context.type_bit(ty, &self.scope)?);
            }
            hidden.push(self.assign("types", Ty::Unit, Value::Types(bits))?.local);
        }
        for position in texts {
            let ty = own.get(*position);
            let ty = ty.ok_or(Problem::Broken(
                "a type argument of an operation is missing",
            ))?;
            hidden.push(self.type_text(ty)?);
        }
        for found in evidence {
            hidden.push(self.evidence(found)?);
        }
        Ok(hidden)
    }

    /// `Ok` with the value of a call, or `Err` with the error of its failure (EFF-19).
    pub(crate) fn try_expression(&mut self, handler: VariableId, value: ExprId) -> Lowered<Valued> {
        let Ty::Effect { arguments, .. } = &self.body.variables[handler].ty else {
            return Err(Problem::Broken("what is caught is not an effect"));
        };
        let error = arguments
            .first()
            .cloned()
            .ok_or(Problem::Broken("a failure without a type"))?;
        let class = self.context.class(&error, &self.scope)?;
        // The clause stops the code with an `Err`, which is an object whatever the error is.
        let token = Value::Token(Class::Object);
        let token = self.local_value("token", Class::Number, token)?;
        let clause = self.context.failure_clause(&self.scope, class)?;
        let mut captured = vec![token];
        captured.extend(self.scope.bits);
        let clause = self.local_value("clause", Class::Object, Value::Closure(clause, captured))?;
        let fields = vec![clause];
        let effect = &self.body.variables[handler].ty;
        let object = self.handler_local(Class::Object, effect)?;
        self.emit(Statement::Let(object, Value::New { tag: 0, fields }));
        self.bind(handler, object);
        let result = self.local("result", Class::Object)?;
        self.emit(Statement::Declare(result));
        let label = self.label();
        self.exits.push(Exit::Handle(Handled {
            token,
            result,
            label,
        }));
        let lowered = self.block(|this| {
            let value = this.expression(value)?;
            this.exits.pop();
            let ok = this.context.result_variant("Ok")?;
            let fields = vec![value.local];
            let ok = this.local_value("ok", Class::Object, Value::New { tag: ok, fields })?;
            this.emit(Statement::Set(result, ok));
            Ok(value.ty)
        });
        let (code, ty) = lowered?;
        self.emit(Statement::Labeled(label, code));
        let ty = self.context.result_type(ty, error)?;
        Ok(Valued { local: result, ty })
    }
}

impl Context<'_> {
    /// Whether the system handles an effect, other than a failure: `main` or a test has it.
    fn is_system(&self, effect: &Ty) -> bool {
        if let Ty::Effect { name, .. } = effect
            && name == "Fail"
        {
            return false;
        }
        let main = self.core.main.as_ref();
        let main = main.and_then(|main| self.code(main.function));
        let main = main.map(|main| &main.body.effects);
        let tests = self.core.tests.iter().map(|test| &test.body.effects);
        let mut rows = tests.chain(main);
        rows.any(|row| types::effects_of(row).is_ok_and(|effects| effects.contains(effect)))
    }

    /// The position of an operation in its effect, and the type of its answer.
    pub(crate) fn operation(&self, effect: &Ty, operation: &str, own: &[Ty]) -> Lowered<(u32, Ty)> {
        let Ty::Effect { id, arguments, .. } = effect else {
            return Err(Problem::Broken(
                "an operation of something that is not an effect",
            ));
        };
        let declaration = self.effect(*id)?;
        let operations = declaration.operations.iter();
        let found = operations
            .enumerate()
            .find(|(_, other)| other.name == operation);
        let (position, declared) =
            found.ok_or(Problem::Broken("an operation that does not exist"))?;
        let mut names = declaration.type_parameters.clone();
        names.extend(declared.type_parameters.iter().cloned());
        let mut all: Vec<Ty> = arguments.to_vec();
        all.extend(own.iter().cloned());
        let mut ty = types::substitute(&declared.result, &names, &all);
        if let Some(error) = &declared.failure {
            // The answer of an operation that can fail is a `Result` (EFF-44).
            ty = self.result_type(ty, types::substitute(error, &names, &all))?;
        }
        let position = u32::try_from(position).map_err(|_| Problem::Broken("many operations"))?;
        Ok((position, ty))
    }

    /// The clause of `raise` that catches a failure, for an error of a class: it stops the code with
    /// `Err` and the error. Its closure holds the token of the caught code, and the bits of the type
    /// parameters of `scope` if it has them.
    fn failure_clause(&mut self, scope: &types::TypeScope, class: Class) -> Lowered<FunctionId> {
        let id = self.reserve()?;
        let local = |name: &str, class: Class| Local {
            name: name.to_owned(),
            class,
            site: None,
            holds: Holds::Value,
        };
        let (closure, handlers, error, token, failure, types) = (
            LocalId(0),
            LocalId(1),
            LocalId(2),
            LocalId(3),
            LocalId(4),
            LocalId(5),
        );
        let class = match class {
            Class::Unknown { bit, .. } => Class::Unknown { types, bit },
            Class::Number | Class::Object => class,
        };
        let locals = vec![
            local("closure", Class::Object),
            local("handlers", Class::Number),
            local("error", class),
            local("token", Class::Number),
            local("failure", Class::Object),
            local("types", Class::Number),
        ];
        let mut statements = vec![Statement::Let(token, Value::Field(closure, 1))];
        if scope.bits.is_some() {
            statements.push(Statement::Let(types, Value::Field(closure, 2)));
        }
        let tag = self.result_variant("Err")?;
        let fields = vec![error];
        statements.push(Statement::Let(failure, Value::New { tag, fields }));
        statements.push(Statement::Unwind {
            value: failure,
            signal: token,
        });
        self.define(
            id,
            Function {
                name: "Fail.raise of try".to_owned(),
                convention: Convention::Code,
                parameters: vec![closure, handlers, error],
                taken: Taken::NOTHING,
                locals,
                body: Block(statements),
            },
        )?;
        Ok(id)
    }

    /// `Result[ok, error]`.
    fn result_type(&self, ok: Ty, error: Ty) -> Lowered<Ty> {
        let declaration = self.result_declaration()?;
        Ok(Ty::Named {
            id: declaration.id,
            name: declaration.name.clone(),
            arguments: Box::new([ok, error]),
        })
    }

    /// The position of a variant of `Result`.
    fn result_variant(&self, name: &str) -> Lowered<u16> {
        let declaration = self.result_declaration()?;
        let Definition::Sum(variants) = &declaration.definition else {
            return Err(Problem::Broken("`Result` is not a sum type"));
        };
        let position = variants.iter().position(|variant| variant.name == name);
        let position = position.ok_or(Problem::Broken("`Result` has no such variant"))?;
        u16::try_from(position).map_err(|_| Problem::Broken("many variants"))
    }

    /// The declaration of `Result` of the prelude: a sum type with `Ok` and `Err`, which each hold
    /// one value.
    fn result_declaration(&self) -> Lowered<&asterion_core::TypeDeclaration> {
        let found = self.core.declared.types.iter().find(|declaration| {
            let Definition::Sum(variants) = &declaration.definition else {
                return false;
            };
            let names: Vec<_> = variants
                .iter()
                .map(|variant| variant.name.as_str())
                .collect();
            declaration.name == "Result" && names == ["Ok", "Err"]
        });
        found.ok_or(Problem::Broken("the program has no `Result`"))
    }
}
