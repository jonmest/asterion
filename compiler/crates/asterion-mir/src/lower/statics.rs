//! Objects and functions that the program needs once: functions as values, and the handlers of the
//! system.

use asterion_abi::{Kind, Returns, RuntimeFunction};
use asterion_core::{Body, OperationType, Ty};
use asterion_span::ItemId;

use crate::lower::context::{Adapter, Context};
use crate::lower::effects::{self, Written};
use crate::lower::types;
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{
    Block, Class, Convention, Function, FunctionId, Local, LocalId, Statement, Static, StaticField,
    StaticId, Value,
};

/// An operation of a system effect that the native target runs with a function of the runtime.
struct SystemOperation {
    /// The effect that declares it.
    effect: &'static str,
    /// Its name in the effect.
    name: &'static str,
    /// The function of the runtime library that does it.
    runtime: RuntimeFunction,
}

/// The operations of the system effects that the native target has.
const SYSTEM_OPERATIONS: [SystemOperation; 8] = [
    SystemOperation {
        effect: "Console",
        name: "print",
        runtime: RuntimeFunction::Print,
    },
    SystemOperation {
        effect: "Console",
        name: "print_line",
        runtime: RuntimeFunction::PrintLine,
    },
    SystemOperation {
        effect: "Console",
        name: "read_line",
        runtime: RuntimeFunction::ReadLine,
    },
    SystemOperation {
        effect: "Console",
        name: "read_all",
        runtime: RuntimeFunction::ReadAll,
    },
    SystemOperation {
        effect: "Env",
        name: "args",
        runtime: RuntimeFunction::EnvArgs,
    },
    SystemOperation {
        effect: "Env",
        name: "var",
        runtime: RuntimeFunction::EnvVar,
    },
    SystemOperation {
        effect: "Clock",
        name: "now",
        runtime: RuntimeFunction::ClockNow,
    },
    SystemOperation {
        effect: "Random",
        name: "bytes",
        runtime: RuntimeFunction::RandomBytes,
    },
];

/// The effects of the system that the native target has.
const SYSTEM_EFFECTS: [&str; 4] = ["Console", "Env", "Clock", "Random"];

/// The function of the runtime library for an operation of a system effect, if there is one.
fn system_runtime(effect: &str, operation: &str) -> Option<RuntimeFunction> {
    SYSTEM_OPERATIONS
        .iter()
        .find(|known| known.effect == effect && known.name == operation)
        .map(|known| known.runtime)
}

impl<'core> Context<'core> {
    /// A function that calls a function of the program, for its value: it gets itself, the
    /// handlers, and the parameters, and passes on the first `hidden` values that it captured.
    pub(crate) fn adapter(&mut self, target: ItemId, hidden: usize) -> Lowered<FunctionId> {
        if let Some(found) = self.adapters.get(&Adapter { target, hidden }) {
            return Ok(*found);
        }
        let code = self
            .code(target)
            .ok_or(Problem::NotYet(Feature::ForeignCode))?;
        let function = self.function(target)?;
        let id = self.reserve()?;
        let mut locals = Vec::new();
        let mut local = |name: &str| {
            let id = LocalId(u32::try_from(locals.len()).unwrap_or(u32::MAX));
            locals.push(Local {
                name: name.to_owned(),
                class: Class::Number,
            });
            id
        };
        let itself = local("closure");
        let handlers = local("handlers");
        let parameters: Vec<_> = code
            .body
            .parameters
            .iter()
            .map(|_| local("parameter"))
            .collect();
        let mut statements = Vec::new();
        let mut arguments = Vec::new();
        for field in 1..=hidden {
            let captured = local("captured");
            let field = u32::try_from(field).map_err(|_| Problem::Broken("many"))?;
            statements.push(Statement::Let(captured, Value::Field(itself, field)));
            arguments.push(captured);
        }
        if !types::effects_of(&code.body.effects)?.is_empty() {
            arguments.push(handlers);
        }
        arguments.extend(parameters.iter().copied());
        let result = local("result");
        statements.push(Statement::Let(result, Value::Call(function, arguments)));
        if !types::effects_of(&code.body.effects)?.is_empty() {
            statements.push(effects::passed_on(local("stopped"), local("signal")));
        }
        statements.push(Statement::Return(result));
        let mut all = vec![itself, handlers];
        all.extend(parameters);
        self.adapters.insert(Adapter { target, hidden }, id);
        self.define(
            id,
            Function {
                name: format!("{} as a value", code.name),
                convention: Convention::Code,
                parameters: all,
                locals,
                body: Block(statements),
            },
        )?;
        Ok(id)
    }

    /// A static closure for a function that captures nothing.
    pub(crate) fn static_closure(&mut self, function: FunctionId) -> Lowered<StaticId> {
        self.add_static(Static::Object {
            kind: Kind::Closure,
            tag: 0,
            fields: vec![StaticField::Code(function)],
        })
    }

    /// The text that finds the handler of an effect.
    pub(crate) fn effect_key(&mut self, effect: &Ty) -> Lowered<StaticId> {
        let key = effect.to_string();
        if let Ty::Effect { arguments, .. } = effect
            && arguments.iter().any(has_parameter)
        {
            return Err(Problem::NotYet(Feature::EffectOfTypeParameter));
        }
        self.text(&key)
    }

    /// Checks that the system can handle an operation.
    pub(crate) fn check_operation(effect: &Ty, operation: &str) -> Lowered<()> {
        let Ty::Effect { name, .. } = effect else {
            return Err(Problem::Broken(
                "an operation of something that is not an effect",
            ));
        };
        if system_runtime(name, operation).is_some() || (name == "Async" && operation == "sleep") {
            return Ok(());
        }
        Err(Problem::NotYet(Feature::SystemEffect(format!(
            "{name}.{operation}"
        ))))
    }

    /// The handlers of the system for the effects of `body`, as pairs of a key and a handler.
    pub(crate) fn system_handlers(
        &mut self,
        body: &'core Body,
        written: Written<'core>,
    ) -> Lowered<StaticId> {
        let mut fields = Vec::new();
        for effect in types::effects_of(&body.effects)? {
            let Ty::Effect { id, name, .. } = effect else {
                return Err(Problem::Broken(
                    "a row with something that is not an effect",
                ));
            };
            if name == "Fail" {
                fields.push(StaticField::Static(self.effect_key(effect)?));
                let handler = self.system_failure(effect, body, written)?;
                fields.push(StaticField::Static(handler));
                continue;
            }
            if name == "Async" {
                fields.push(StaticField::Static(self.effect_key(effect)?));
                fields.push(StaticField::Static(self.async_handler()?));
                continue;
            }
            if !SYSTEM_EFFECTS.contains(&name.as_str()) {
                return Err(Problem::NotYet(Feature::SystemEffect(name.clone())));
            }
            let key = self.effect_key(effect)?;
            let handler = self.handler(*id)?;
            fields.push(StaticField::Static(key));
            fields.push(StaticField::Static(handler));
        }
        self.add_static(Static::Object {
            kind: Kind::Fields,
            tag: 0,
            fields,
        })
    }

    /// The handler of a system effect: a closure for each operation, in the order of the
    /// declaration.
    fn handler(&mut self, effect: ItemId) -> Lowered<StaticId> {
        let declaration = self.effect(effect)?;
        let mut fields = Vec::new();
        for operation in &declaration.operations {
            let runtime = system_runtime(&declaration.name, &operation.name);
            let function = self.system_clause(&declaration.name, operation, runtime)?;
            fields.push(StaticField::Static(self.static_closure(function)?));
        }
        self.add_static(Static::Object {
            kind: Kind::Fields,
            tag: 0,
            fields,
        })
    }

    /// A clause of a handler of the system, which calls the runtime library with its own
    /// parameters, or, for an operation that the native target does not have, panics.
    fn system_clause(
        &mut self,
        effect: &str,
        operation: &OperationType,
        runtime: Option<RuntimeFunction>,
    ) -> Lowered<FunctionId> {
        let mut locals = Vec::new();
        let ClauseParameters {
            parameters,
            arguments,
        } = self.system_parameters(operation, &mut locals)?;
        let statements = if let Some(runtime) = runtime {
            self.runtime_statements(runtime, operation, &arguments, &mut locals)?
        } else {
            let message =
                self.text(&format!("not yet on the native target: {}", operation.name))?;
            let kept = add_local(&mut locals, "message", Class::Object)?;
            vec![
                Statement::Let(kept, Value::Static(message)),
                Statement::Panic(kept),
            ]
        };
        let id = self.reserve()?;
        self.define(
            id,
            Function {
                name: format!("{effect}.{}", operation.name),
                convention: Convention::Code,
                parameters,
                locals,
                body: Block(statements),
            },
        )?;
        Ok(id)
    }

    /// The parameters of a clause of a system handler: the closure, the handlers, and the
    /// parameters of the operation, which it calls the runtime library with.
    fn system_parameters(
        &mut self,
        operation: &OperationType,
        locals: &mut Vec<Local>,
    ) -> Lowered<ClauseParameters> {
        let closure = add_local(locals, "closure", Class::Number)?;
        let handlers = add_local(locals, "handlers", Class::Number)?;
        let mut parameters = vec![closure, handlers];
        let mut arguments = Vec::new();
        for parameter in &operation.parameters {
            let class = self.class(parameter, &types::TypeScope::default())?;
            let local = add_local(locals, "argument", class)?;
            parameters.push(local);
            arguments.push(local);
        }
        Ok(ClauseParameters {
            parameters,
            arguments,
        })
    }

    /// The statements of a clause of a system handler that calls its runtime function.
    fn runtime_statements(
        &mut self,
        runtime: RuntimeFunction,
        operation: &OperationType,
        arguments: &[LocalId],
        locals: &mut Vec<Local>,
    ) -> Lowered<Vec<Statement>> {
        if runtime.parameters() != arguments.len() {
            return Err(Problem::Broken(
                "a system operation and its runtime function take different parameters",
            ));
        }
        let called = Value::Runtime(runtime, arguments.to_vec());
        match runtime.returns() {
            Returns::Word => {
                let class = self.class(&operation.result, &types::TypeScope::default())?;
                let result = add_local(locals, "result", class)?;
                Ok(vec![
                    Statement::Let(result, called),
                    Statement::Return(result),
                ])
            }
            Returns::Nothing => {
                let done = add_local(locals, "done", Class::Number)?;
                let unit = add_local(locals, "unit", Class::Number)?;
                Ok(vec![
                    Statement::Let(done, called),
                    Statement::Let(unit, Value::Number(0)),
                    Statement::Return(unit),
                ])
            }
            Returns::Pair | Returns::Panic => Err(Problem::Broken(
                "a system operation whose runtime function does not give back a word",
            )),
        }
    }
}

/// The parameters of a clause of a system handler, and the arguments that it gives the runtime
/// library.
struct ClauseParameters {
    /// Its own parameters: the closure, the handlers, and the operation's parameters.
    parameters: Vec<LocalId>,
    /// Its parameters that are the arguments of the operation.
    arguments: Vec<LocalId>,
}

/// Adds a local with a name and a class, and gives its number.
fn add_local(locals: &mut Vec<Local>, name: &str, class: Class) -> Lowered<LocalId> {
    let id = LocalId(u32::try_from(locals.len()).map_err(|_| Problem::Broken("many"))?);
    locals.push(Local {
        name: name.to_owned(),
        class,
    });
    Ok(id)
}

/// Whether a type mentions a type parameter.
pub(crate) fn has_parameter(ty: &Ty) -> bool {
    match ty {
        Ty::Parameter(_) | Ty::Associated(_) => true,
        Ty::Named { arguments, .. } | Ty::Effect { arguments, .. } => {
            arguments.iter().any(has_parameter)
        }
        Ty::Tuple(parts) | Ty::Row(parts) => parts.iter().any(has_parameter),
        Ty::Array(element) => has_parameter(element),
        Ty::Function {
            parameters,
            result,
            effects,
        } => {
            parameters.iter().any(has_parameter) || has_parameter(result) || has_parameter(effects)
        }
        Ty::Integer(_) | Ty::Float(_) | Ty::Char | Ty::Bool | Ty::String | Ty::Unit | Ty::Never => {
            false
        }
    }
}
