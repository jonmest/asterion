//! The functions of `std/async`, which the runtime library does with its scheduler (EFF-21 to
//! EFF-24, EFF-46 to EFF-48), and the handler of `Async` that it answers itself.

use asterion_abi::{Kind, RuntimeFunction, SYSTEM_ASYNC};
use asterion_core::{AsyncOperation, Effects, ExprId, Integer, Ty};
use asterion_mir::{Holds, Taken};

use crate::code::function::{Lowering, Valued};
use crate::context::Context;
use crate::effects;
use crate::problem::{Lowered, Problem};
use crate::types;
use asterion_mir::Value;
use asterion_mir::{
    Block, Class, Convention, Function, Local, LocalId, Statement, Static, StaticField, StaticId,
};

impl Lowering<'_, '_> {
    /// A function of `std/async` with its arguments.
    pub(crate) fn async_operation(
        &mut self,
        operation: AsyncOperation,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        let mut values = Vec::new();
        for argument in arguments {
            values.push(self.expression(*argument)?);
        }
        match (operation, values.as_slice()) {
            (AsyncOperation::Scope, [body]) => {
                self.with_body(RuntimeFunction::AsyncScope, body, effects)
            }
            (AsyncOperation::Timeout, [limit, body]) => self.timeout(limit, body, effects),
            (AsyncOperation::Simulate, [body]) => self.simulate(body, effects),
            (AsyncOperation::Locked, [lock, body]) => self.locked(lock, body, effects),
            (AsyncOperation::LockedNow, [lock, body]) => self.locked_now(lock, body, effects),
            (AsyncOperation::Check, []) => {
                let handlers = self.async_handlers(effects)?;
                let key = self.async_key(&effects.row)?;
                self.waits(RuntimeFunction::AsyncCheck, vec![handlers, key], Ty::Unit)
            }
            (AsyncOperation::Spawn, [scope, task]) => {
                let result = result_of(&task.ty)?;
                let objects = self.holds_objects(&result)?;
                let arguments = vec![scope.local()?, task.local()?, objects];
                self.waits(RuntimeFunction::AsyncSpawn, arguments, opaque(result))
            }
            (AsyncOperation::Chance, []) => {
                let arguments = vec![self.async_handlers(effects)?, self.async_key(&effects.row)?];
                let number = Ty::Integer(Integer::I64);
                self.runtime_word(RuntimeFunction::AsyncChance, arguments, number)
            }
            (AsyncOperation::Wait, [task]) => {
                let result = argument_of(&task.ty)?;
                self.waits(RuntimeFunction::AsyncWait, vec![task.local()?], result)
            }
            (AsyncOperation::Cancel, [task]) => {
                self.runtime_nothing(RuntimeFunction::AsyncCancel, vec![task.local()?])
            }
            _ => self.channel_operation(operation, &values),
        }
    }

    /// The functions of locks and channels, which do not need the handlers.
    fn channel_operation(
        &mut self,
        operation: AsyncOperation,
        values: &[Valued],
    ) -> Lowered<Valued> {
        let object = || opaque(Ty::Unit);
        match (operation, values) {
            (AsyncOperation::Lock, [places]) => {
                self.runtime_word(RuntimeFunction::AsyncLock, vec![places.local()?], object())
            }
            (AsyncOperation::Channel, [scope, capacity]) => {
                let arguments = vec![scope.local()?, capacity.local()?];
                self.runtime_word(RuntimeFunction::AsyncChannel, arguments, object())
            }
            (AsyncOperation::Answer, [inbox]) => {
                self.runtime_word(RuntimeFunction::AsyncAnswer, vec![inbox.local()?], object())
            }
            (AsyncOperation::Send, [channel, value]) => {
                let objects = self.holds_objects(&value.ty)?;
                let arguments = vec![channel.local()?, value.local()?, objects];
                self.waits(RuntimeFunction::AsyncSend, arguments, Ty::Bool)
            }
            (AsyncOperation::Receive, [channel]) => {
                let option = self.option_type(argument_of(&channel.ty)?)?;
                let raw = self.waits(
                    RuntimeFunction::AsyncReceive,
                    vec![channel.local()?],
                    option.clone(),
                )?;
                self.option_from_regular(raw, &option)
            }
            (AsyncOperation::Close, [channel]) => {
                self.runtime_nothing(RuntimeFunction::AsyncClose, vec![channel.local()?])
            }
            (AsyncOperation::TrySend, [channel, value]) => {
                let objects = self.holds_objects(&value.ty)?;
                let arguments = vec![channel.local()?, value.local()?, objects];
                self.runtime_word(RuntimeFunction::AsyncTrySend, arguments, Ty::Bool)
            }
            _ => self.publisher_operation(operation, values),
        }
    }

    /// The functions of publishers.
    fn publisher_operation(
        &mut self,
        operation: AsyncOperation,
        values: &[Valued],
    ) -> Lowered<Valued> {
        let object = || opaque(Ty::Unit);
        match (operation, values) {
            (AsyncOperation::Publisher, [scope]) => self.runtime_word(
                RuntimeFunction::AsyncPublisher,
                vec![scope.local()?],
                object(),
            ),
            (AsyncOperation::Subscribe, [publisher, capacity]) => {
                let arguments = vec![publisher.local()?, capacity.local()?];
                self.runtime_word(RuntimeFunction::AsyncSubscribe, arguments, object())
            }
            (AsyncOperation::Publish, [publisher, value]) => {
                let objects = self.holds_objects(&value.ty)?;
                let arguments = vec![publisher.local()?, value.local()?, objects];
                self.runtime_nothing(RuntimeFunction::AsyncPublish, arguments)
            }
            (AsyncOperation::Elapsed, []) => {
                let micros = Ty::Integer(Integer::I64);
                self.runtime_word(RuntimeFunction::AsyncElapsed, Vec::new(), micros)
            }
            (AsyncOperation::Subscribers, [publisher]) => {
                let usize = Ty::Integer(Integer::Usize);
                self.runtime_word(
                    RuntimeFunction::AsyncSubscribers,
                    vec![publisher.local()?],
                    usize,
                )
            }
            _ => Err(Problem::Broken(
                "a function of `std/async` with other arguments",
            )),
        }
    }

    /// `async.scope(body)`.
    fn with_body(
        &mut self,
        function: RuntimeFunction,
        body: &Valued,
        effects: &Effects,
    ) -> Lowered<Valued> {
        let result = result_of(&body.ty)?;
        let handlers = self.async_handlers(effects)?;
        let key = self.async_key(&effects.row)?;
        let objects = self.holds_objects(&result)?;
        self.waits(
            function,
            vec![body.local()?, handlers, key, objects],
            result,
        )
    }

    /// `async.timeout(limit, body)`.
    fn timeout(&mut self, limit: &Valued, body: &Valued, effects: &Effects) -> Lowered<Valued> {
        let result = result_of(&body.ty)?;
        let handlers = self.async_handlers(effects)?;
        let key = self.async_key(&effects.row)?;
        let objects = self.holds_objects(&result)?;
        let option = self.option_type(result)?;
        let arguments = vec![limit.local()?, body.local()?, handlers, key, objects];
        let raw = self.waits(RuntimeFunction::AsyncTimeout, arguments, option.clone())?;
        self.option_from_regular(raw, &option)
    }

    /// `async.simulated(body)`: the key of `Async` comes from the type of `body`.
    fn simulate(&mut self, body: &Valued, effects: &Effects) -> Lowered<Valued> {
        let Ty::Function {
            result,
            effects: row,
            ..
        } = &body.ty
        else {
            return Err(Problem::Broken(
                "`async.simulated` of something that is not a function",
            ));
        };
        let handlers = self.async_handlers(effects)?;
        let key = self.async_key(row)?;
        let system = self.context.async_handler()?;
        let system = self.local_value("system", Class::Number, Value::Static(system))?;
        let arguments = vec![body.local()?, handlers, key, system];
        self.waits(
            RuntimeFunction::AsyncSimulate,
            arguments,
            (**result).clone(),
        )
    }

    /// `lock.run(body)`.
    fn locked(&mut self, lock: &Valued, body: &Valued, effects: &Effects) -> Lowered<Valued> {
        let result = result_of(&body.ty)?;
        let handlers = self.async_handlers(effects)?;
        let key = self.async_key(&effects.row)?;
        let arguments = vec![lock.local()?, body.local()?, handlers, key];
        self.waits(RuntimeFunction::AsyncLocked, arguments, result)
    }

    /// `lock.run_now(body)`.
    fn locked_now(&mut self, lock: &Valued, body: &Valued, effects: &Effects) -> Lowered<Valued> {
        let result = result_of(&body.ty)?;
        let handlers = self.async_handlers(effects)?;
        let key = self.async_key(&effects.row)?;
        let objects = self.holds_objects(&result)?;
        let option = self.option_type(result)?;
        let arguments = vec![lock.local()?, body.local()?, handlers, key, objects];
        let raw = self.waits(RuntimeFunction::AsyncLockedNow, arguments, option.clone())?;
        self.option_from_regular(raw, &option)
    }

    /// The handlers that the call passes on, which the runtime library calls closures with.
    fn async_handlers(&mut self, effects: &Effects) -> Lowered<LocalId> {
        self.handlers_with(effects, Vec::new())
    }

    /// The key of `Async` in a row.
    fn async_key(&mut self, row: &Ty) -> Lowered<LocalId> {
        let effects = types::effects_of(row)?;
        // The program can have another effect with this name.
        let known = self.context.core.async_effect;
        let mut effects = effects.iter();
        let found =
            effects.find(|effect| matches!(effect, Ty::Effect { id, .. } if Some(*id) == known));
        let effect = found.ok_or(Problem::Broken("a function of `std/async` without `Async`"))?;
        let key = self.context.effect_key(effect)?;
        self.local_value("key", Class::Number, Value::Static(key))
    }

    /// Calls a function of the runtime library that can wait, and so be cancelled.
    pub(super) fn waits(
        &mut self,
        function: RuntimeFunction,
        arguments: Vec<LocalId>,
        ty: Ty,
    ) -> Lowered<Valued> {
        let called = self.assign("waited", ty, Value::Runtime(function, arguments))?;
        self.check_stop()?;
        Ok(called)
    }

    fn runtime_word(
        &mut self,
        function: RuntimeFunction,
        arguments: Vec<LocalId>,
        ty: Ty,
    ) -> Lowered<Valued> {
        self.assign("made", ty, Value::Runtime(function, arguments))
    }

    pub(super) fn runtime_nothing(
        &mut self,
        function: RuntimeFunction,
        arguments: Vec<LocalId>,
    ) -> Lowered<Valued> {
        self.local_value("done", Class::Number, Value::Runtime(function, arguments))?;
        self.number(Ty::Unit, 0)
    }
}

/// The type of the result of a function.
fn result_of(ty: &Ty) -> Lowered<Ty> {
    if let Ty::Function { result, .. } = ty {
        return Ok((**result).clone());
    }
    Err(Problem::Broken("a body that is not a function"))
}

/// The type argument of a task, a channel, or a cell.
pub(super) fn argument_of(ty: &Ty) -> Lowered<Ty> {
    if let Ty::Named { arguments, .. } = ty {
        return arguments.first().cloned().ok_or(Problem::Broken(
            "a task, channel, or cell without a type argument",
        ));
    }
    Err(Problem::Broken("a task, channel, or cell of another type"))
}

/// The type of a value of the runtime library, which is an object of its own.
fn opaque(result: Ty) -> Ty {
    Ty::Function {
        parameters: Box::new([]),
        result: Box::new(result),
        effects: Box::new(Ty::Row(Box::new([]))),
    }
}

impl Context<'_> {
    /// The handler of `Async` of the system: one closure for `sleep`, which the runtime library
    /// answers with the scheduler that runs (EFF-41).
    pub(crate) fn async_handler(&mut self) -> Lowered<StaticId> {
        if let Some(found) = self.async_handler {
            return Ok(found);
        }
        let mut locals = Vec::new();
        let mut local = |name: &str| {
            let id = LocalId(u32::try_from(locals.len()).unwrap_or(u32::MAX));
            locals.push(Local {
                name: name.to_owned(),
                class: Class::Number,
                site: None,
                holds: Holds::Value,
            });
            id
        };
        let closure = local("closure");
        let handlers = local("handlers");
        let micros = local("micros");
        let result = local("result");
        let statements = vec![
            Statement::Let(
                result,
                Value::Runtime(RuntimeFunction::AsyncSleep, vec![closure, micros]),
            ),
            effects::passed_on(local("stopped"), local("signal")),
            Statement::Return(result),
        ];
        let id = self.reserve()?;
        self.define(
            id,
            Function {
                name: "Async.sleep".to_owned(),
                convention: Convention::Code,
                parameters: vec![closure, handlers, micros],
                taken: Taken::NOTHING,
                further: Vec::new(),
                locals,
                body: Block(statements),
            },
        )?;
        let sleep = self.static_closure(id)?;
        let handler = self.add_static(Static::Object {
            kind: Kind::Fields,
            tag: SYSTEM_ASYNC,
            fields: vec![StaticField::Static(sleep)],
        })?;
        self.async_handler = Some(handler);
        Ok(handler)
    }
}
