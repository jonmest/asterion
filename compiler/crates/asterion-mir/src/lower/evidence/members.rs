//! The functions of implementations as closures in the objects of evidence, and calls of them.

use asterion_core::{Evidence, TraitFunction, Ty, Used};
use asterion_span::ItemId;

use crate::lower::context::{Adapter, Context};
use crate::lower::effects;
use crate::lower::evidence::chosen;
use crate::lower::evidence::objects::{self, Builder, Code, Entry, Given};
use crate::lower::function::{Lowering, Valued};
use crate::lower::types::{self, TypeScope};
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{Class, FunctionId, LocalId, Statement, TypeBit, Value};

/// What the closure of a function of an implementation gets, besides itself and the object.
struct Forwarded {
    handlers: LocalId,
    /// The word with the bits of all type parameters of the function of the trait.
    types: Option<LocalId>,
    /// The evidence for the needs of the function of its own.
    evidence: Vec<LocalId>,
    parameters: Vec<LocalId>,
}

impl Context<'_> {
    /// The code of the closure for a function of an implementation, which calls the function with
    /// what the implementation got (in the object) and what the caller passes.
    pub(crate) fn member_entry(&mut self, entry: Entry) -> Lowered<FunctionId> {
        let implementation = self.implementation(entry.implementation)?;
        let member = implementation.functions.get(entry.position);
        let member = member.ok_or(Problem::Broken("a function of an implementation"))?;
        let (traited, position) = self.member(member.wanted)?;
        let wanted = traited.functions.get(position);
        let wanted = wanted.ok_or(Problem::Broken("a function of a trait"))?;
        let count = self.signature(member.wanted)?.parameters.len();
        let id = self.reserve()?;
        let mut code = Code::new(self);
        let itself = code.add_local("closure", Class::Number)?;
        let object = code.add_local("evidence", Class::Object)?;
        let forwarded = forwarded_parameters(&mut code, wanted, count)?;
        let mut field = traited.functions.len() + implementation.required.len();
        if !implementation.types.is_empty() {
            field += 1;
        }
        let mut bits = None;
        if !implementation.type_parameters.is_empty() {
            bits = Some(code.let_local("types", Class::Number, field_of(object, field)?)?);
            field += 1;
        }
        let mut evidence = Vec::new();
        for _ in &implementation.needs {
            evidence.push(code.let_local("evidence", Class::Object, field_of(object, field)?)?);
            field += 1;
        }
        let needs: Vec<_> = implementation.needs.iter().map(|need| need.of).collect();
        let scope = match bits {
            Some(bits) => {
                let parameters = implementation.type_parameters.clone();
                let given = (&evidence[..], &implementation.needs[..]);
                chosen::widen(&mut code, parameters, bits, given)?
            }
            None => TypeScope::default(),
        };
        let given = Given {
            evidence: &evidence,
            needs: &needs,
            own: Some(object),
            types: &scope,
        };
        let result = forward(&mut code, &given, &member.used, &forwarded)?;
        code.add(Statement::Return(result));
        let mut parameters = vec![itself, forwarded.handlers, object];
        parameters.extend(forwarded.types);
        parameters.extend(forwarded.evidence.iter().copied());
        parameters.extend(forwarded.parameters.iter().copied());
        let name = format!("{}.{}", implementation.name, member.name);
        code.define(id, name, parameters)?;
        Ok(id)
    }

    /// The code of a function of a trait as a value: it captures the object of the evidence and
    /// the rest of the `hidden` values that a call passes, and calls the closure in the object.
    pub(crate) fn member_adapter(&mut self, wanted: ItemId, hidden: usize) -> Lowered<FunctionId> {
        let key = Adapter {
            target: wanted,
            hidden,
        };
        if let Some(found) = self.member_adapters.get(&key) {
            return Ok(*found);
        }
        let (_, position) = self.member(wanted)?;
        let count = self.signature(wanted)?.parameters.len();
        let id = self.reserve()?;
        let mut code = Code::new(self);
        let itself = code.add_local("closure", Class::Number)?;
        let handlers = code.add_local("handlers", Class::Number)?;
        let mut parameters = Vec::new();
        for _ in 0..count {
            parameters.push(code.add_local("parameter", Class::Number)?);
        }
        let mut arguments = vec![handlers];
        for field in 1..=hidden {
            arguments.push(code.let_local("captured", Class::Number, field_of(itself, field)?)?);
        }
        let object = *arguments
            .get(1)
            .ok_or(Problem::Broken("a function of a trait without evidence"))?;
        let member = code.let_local("member", Class::Number, field_of(object, position)?)?;
        arguments.extend(parameters.iter().copied());
        let value = Value::CallClosure(member, arguments);
        let result = code.let_local("result", Class::Number, value)?;
        pass_on_stop(&mut code)?;
        code.add(Statement::Return(result));
        let mut all = vec![itself, handlers];
        all.extend(parameters);
        code.define(id, "a function of a trait as a value".to_owned(), all)?;
        self.member_adapters.insert(key, id);
        Ok(id)
    }
}

/// The parameters of the closure of a function of an implementation after itself and the object.
fn forwarded_parameters(
    code: &mut Code<'_, '_>,
    wanted: &TraitFunction,
    count: usize,
) -> Lowered<Forwarded> {
    let handlers = code.add_local("handlers", Class::Number)?;
    let mut types = None;
    if wanted.type_parameters.len() > 1 {
        types = Some(code.add_local("types", Class::Number)?);
    }
    let mut evidence = Vec::new();
    for _ in wanted.needs.iter().skip(1) {
        evidence.push(code.add_local("evidence", Class::Object)?);
    }
    let mut parameters = Vec::new();
    for _ in 0..count {
        parameters.push(code.add_local("parameter", Class::Number)?);
    }
    Ok(Forwarded {
        handlers,
        types,
        evidence,
        parameters,
    })
}

/// Calls the function that a member of an implementation uses, and gives back its result.
fn forward(
    code: &mut Code<'_, '_>,
    given: &Given<'_>,
    used: &Used,
    forwarded: &Forwarded,
) -> Lowered<LocalId> {
    let mut arguments = Vec::new();
    if used.member.is_some() {
        // An `opaque` type uses the implementation of the type inside (MOD-17).
        let first = used.evidence.first();
        let first = first.ok_or(Problem::Broken("a function of a trait without evidence"))?;
        let object = objects::make(code, given, first)?;
        let (_, position) = code.context().member(used.function)?;
        let member = code.let_local("member", Class::Number, field_of(object, position)?)?;
        arguments.extend([forwarded.handlers, object]);
        arguments.extend(forwarded.types);
        arguments.extend(forwarded.evidence.iter().copied());
        arguments.extend(forwarded.parameters.iter().copied());
        let result = code.let_local(
            "result",
            Class::Number,
            Value::CallClosure(member, arguments),
        )?;
        pass_on_stop(code)?;
        return Ok(result);
    }
    let function = code.context().code(used.function);
    let function = function.ok_or(Problem::NotYet(Feature::ForeignCode))?;
    if !function.type_parameters.is_empty() {
        let mut bits = Vec::new();
        for ty in &used.types {
            bits.push(code.context().type_bit(ty, given.types)?);
        }
        for own in 1..=function
            .type_parameters
            .len()
            .saturating_sub(used.types.len())
        {
            let types = forwarded
                .types
                .ok_or(Problem::Broken("no type parameters"))?;
            let bit = u32::try_from(own).map_err(|_| Problem::Broken("many"))?;
            bits.push(TypeBit::From { types, bit });
        }
        arguments.push(code.let_local("types", Class::Number, Value::Types(bits))?);
    }
    for evidence in &used.evidence {
        arguments.push(objects::make(code, given, evidence)?);
    }
    arguments.extend(forwarded.evidence.iter().copied());
    if !types::effects_of(&function.body.effects)?.is_empty() {
        arguments.push(forwarded.handlers);
    }
    arguments.extend(forwarded.parameters.iter().copied());
    let called = code.context().function(used.function)?;
    let result = code.let_local("result", Class::Number, Value::Call(called, arguments))?;
    if !types::effects_of(&function.body.effects)?.is_empty() {
        pass_on_stop(code)?;
    }
    Ok(result)
}

/// After the call of a function that can be stopped: gives its stop signal to the caller (ARC-26),
/// as the closure of a function as a value does.
fn pass_on_stop(code: &mut Code<'_, '_>) -> Lowered<()> {
    let value = code.add_local("stopped", Class::Number)?;
    let signal = code.add_local("signal", Class::Number)?;
    code.add(effects::passed_on(value, signal));
    Ok(())
}

/// `Value::Field` with a position that fits.
fn field_of(object: LocalId, position: usize) -> Lowered<Value> {
    let position = u32::try_from(position).map_err(|_| Problem::Broken("many fields"))?;
    Ok(Value::Field(object, position))
}

impl Lowering<'_, '_> {
    /// The object that says how a type implements a trait.
    pub(crate) fn evidence(&mut self, evidence: &Evidence) -> Lowered<LocalId> {
        let given_evidence = self.evidence.clone();
        let needs = self.needs.clone();
        let scope = self.scope.clone();
        let given = Given {
            evidence: &given_evidence,
            needs: &needs,
            own: None,
            types: &scope,
        };
        objects::make(self, &given, evidence)
    }

    /// The object of the evidence of a call of a function of a trait, and the values that the
    /// closure in it gets after the object: the bits of the type parameters of the function, if
    /// it has its own, and the evidence for its own needs.
    pub(crate) fn member_hidden(&mut self, used: &Used) -> Lowered<Vec<LocalId>> {
        let (traited, position) = self.context.member(used.function)?;
        let wanted = traited.functions.get(position);
        let wanted = wanted.ok_or(Problem::Broken("a function of a trait"))?;
        let (first, own) = used
            .evidence
            .split_first()
            .ok_or(Problem::Broken("a function of a trait without evidence"))?;
        let mut hidden = vec![self.evidence(first)?];
        if wanted.type_parameters.len() > 1 {
            let mut bits = Vec::new();
            for ty in &used.types {
                bits.push(self.context.type_bit(ty, &self.scope)?);
            }
            hidden.push(self.assign("types", Ty::Unit, Value::Types(bits))?.local);
        }
        for evidence in own {
            hidden.push(self.evidence(evidence)?);
        }
        Ok(hidden)
    }

    /// A function of a trait as a value: a closure that captures the evidence.
    pub(crate) fn member_value(&mut self, used: &Used, ty: Ty) -> Lowered<Valued> {
        let captured = self.member_hidden(used)?;
        let adapter = self.context.member_adapter(used.function, captured.len())?;
        self.assign("function", ty, Value::Closure(adapter, captured))
    }
}
