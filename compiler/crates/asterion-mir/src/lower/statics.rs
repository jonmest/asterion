//! Objects and functions that the program needs once: functions as values, evidence for
//! implementations without type parameters, and the handlers of the system.

use asterion_abi::{Kind, RuntimeFunction};
use asterion_core::{Evidence, Trait, Ty};
use asterion_span::ItemId;

use crate::lower::context::{Adapter, Context};
use crate::lower::types;
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{
    Block, Class, Convention, Function, FunctionId, Local, LocalId, Statement, Static, StaticField,
    StaticId, Value,
};

/// The operations of `Console` that the native target has.
const CONSOLE: [(&str, RuntimeFunction); 2] = [
    ("print", RuntimeFunction::Print),
    ("print_line", RuntimeFunction::PrintLine),
];

impl<'core> Context<'core> {
    /// The trait of a function of a trait, and the position of the function in it.
    pub(crate) fn member(&self, function: ItemId) -> Lowered<(&'core Trait, usize)> {
        for declared in &self.core.traits {
            let position = declared
                .functions
                .iter()
                .position(|wanted| wanted.id == function);
            if let Some(position) = position {
                return Ok((declared, position));
            }
        }
        Err(Problem::Broken("a function of a trait that does not exist"))
    }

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

    /// The object for an implementation without type parameters: a closure for each function of
    /// the trait, in the order of the trait, and then the objects of the traits it requires.
    pub(crate) fn static_evidence(&mut self, id: ItemId) -> Lowered<StaticId> {
        if let Some(found) = self.evidence.get(&id) {
            return Ok(*found);
        }
        let implementation = self.implementation(id)?;
        if !implementation.type_parameters.is_empty() || !implementation.needs.is_empty() {
            return Err(Problem::NotYet(Feature::GenericImplementation));
        }
        let mut members = Vec::new();
        for member in &implementation.functions {
            let (_, position) = self.member(member.wanted)?;
            let used = &member.used;
            let is_plain = used.member.is_none() && used.types.is_empty();
            if !is_plain || !used.evidence.is_empty() {
                return Err(Problem::NotYet(Feature::GenericImplementation));
            }
            let adapter = self.adapter(used.function, 0)?;
            members.push((position, StaticField::Static(self.static_closure(adapter)?)));
        }
        members.sort_by_key(|(position, _)| *position);
        let mut fields: Vec<_> = members.into_iter().map(|(_, field)| field).collect();
        for required in &implementation.required {
            let Evidence::Implementation {
                id,
                types,
                evidence,
            } = &required.evidence
            else {
                return Err(Problem::NotYet(Feature::RequiredTrait));
            };
            if !types.is_empty() || !evidence.is_empty() {
                return Err(Problem::NotYet(Feature::RequiredTrait));
            }
            fields.push(StaticField::Static(self.static_evidence(*id)?));
        }
        let object = self.add_static(Static::Object {
            kind: Kind::Fields,
            tag: 0,
            fields,
        })?;
        self.evidence.insert(id, object);
        Ok(object)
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
    pub(crate) fn check_operation(&self, effect: &Ty, operation: &str) -> Lowered<()> {
        let Ty::Effect { name, .. } = effect else {
            return Err(Problem::Broken(
                "an operation of something that is not an effect",
            ));
        };
        if name == "Console" && CONSOLE.iter().any(|(known, _)| *known == operation) {
            return Ok(());
        }
        Err(Problem::NotYet(Feature::SystemEffect(format!(
            "{name}.{operation}"
        ))))
    }

    /// The handlers of the system for a row of effects, as pairs of a key and a handler.
    pub(crate) fn system_handlers(&mut self, row: &Ty) -> Lowered<StaticId> {
        let mut fields = Vec::new();
        for effect in types::effects_of(row)? {
            let Ty::Effect { id, name, .. } = effect else {
                return Err(Problem::Broken(
                    "a row with something that is not an effect",
                ));
            };
            if name != "Console" {
                return Err(Problem::NotYet(Feature::SystemEffect(name.clone())));
            }
            let key = self.effect_key(effect)?;
            let handler = self.console(*id)?;
            fields.push(StaticField::Static(key));
            fields.push(StaticField::Static(handler));
        }
        self.add_static(Static::Object {
            kind: Kind::Fields,
            tag: 0,
            fields,
        })
    }

    /// The handler of `Console`: a closure for each operation, in the order of the declaration.
    fn console(&mut self, effect: ItemId) -> Lowered<StaticId> {
        let declaration = self.effect(effect)?;
        let mut fields = Vec::new();
        for operation in &declaration.operations {
            let found = CONSOLE.iter().find(|(name, _)| *name == operation.name);
            let function = match found {
                Some((_, runtime)) => self.system_clause(&operation.name, Some(*runtime))?,
                None => self.system_clause(&operation.name, None)?,
            };
            fields.push(StaticField::Static(self.static_closure(function)?));
        }
        self.add_static(Static::Object {
            kind: Kind::Fields,
            tag: 0,
            fields,
        })
    }

    /// A clause of a handler of the system, which calls the runtime library with its one
    /// parameter, or, for an operation that the native target does not have, panics.
    fn system_clause(
        &mut self,
        name: &str,
        runtime: Option<RuntimeFunction>,
    ) -> Lowered<FunctionId> {
        let id = self.reserve()?;
        let local = |name: &str| Local {
            name: name.to_owned(),
            class: Class::Number,
        };
        let names = ["closure", "handlers", "text", "done", "unit"];
        let locals = names.into_iter().map(local).collect();
        let statements = match runtime {
            Some(runtime) => vec![
                Statement::Let(LocalId(3), Value::Runtime(runtime, vec![LocalId(2)])),
                Statement::Let(LocalId(4), Value::Number(0)),
                Statement::Return(LocalId(4)),
            ],
            None => {
                let message = self.text(&format!("not yet on the native target: {name}"))?;
                vec![
                    Statement::Let(LocalId(3), Value::Static(message)),
                    Statement::Panic(LocalId(3)),
                ]
            }
        };
        self.define(
            id,
            Function {
                name: format!("Console.{name}"),
                convention: Convention::Code,
                parameters: vec![LocalId(0), LocalId(1), LocalId(2)],
                locals,
                body: Block(statements),
            },
        )?;
        Ok(id)
    }
}

/// Whether a type mentions a type parameter.
fn has_parameter(ty: &Ty) -> bool {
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
