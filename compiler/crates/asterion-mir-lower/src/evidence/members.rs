//! The functions of implementations as closures in the objects of evidence, and calls of them.

use asterion_core::{Evidence, Function as CoreFunction, Implementation, TraitFunction, Ty, Used};
use asterion_mir::{Convention, Holds, Taken};
use asterion_span::ItemId;

use super::results::implementation_result_class;
use crate::code::function::{Lowering, Valued};
use crate::context::{Adapter, Context};
use crate::effects::{self, OwnHandler};
use crate::evidence::builder::{Builder, Code};
use crate::evidence::chosen;
use crate::evidence::objects::{self, Entry, Given};
use crate::evidence::parameters;
use crate::problem::{Feature, Lowered, Problem};
use crate::statics;
use crate::types::{self, TypeScope};
use asterion_mir::{Class, FunctionId, LocalId, Statement, StaticId};
use asterion_mir::{TypeBit, Value};

/// What the closure of a function of an implementation gets, besides itself and the object.
pub(super) struct Forwarded {
    handlers: LocalId,
    /// The handlers that it gets as parameters of their own, for the effects of the function of the trait.
    own: Vec<OwnHandler>,
    /// The word with the bits of all type parameters of the function of the trait.
    pub(super) types: Option<LocalId>,
    /// The text of each type parameter of the function of the trait that it gets.
    texts: Vec<OwnText>,
    /// The evidence for the needs of the function of its own.
    evidence: Vec<LocalId>,
    parameters: Vec<LocalId>,
}

/// The local with the text of a type parameter of the function of a trait, by its position.
struct OwnText {
    position: usize,
    local: LocalId,
}

impl Context<'_> {
    /// The code of the closure for a function of an implementation, which calls the function with
    /// what the implementation got (in the object) and what the caller passes.
    pub(crate) fn member_entry(&mut self, entry: Entry, id: FunctionId) -> Lowered<()> {
        let implementation = self.implementation(entry.implementation)?;
        let member = implementation.functions.get(entry.position);
        let member = member.ok_or(Problem::Broken("a function of an implementation"))?;
        let (traited, position) = self.member(member.wanted)?;
        let wanted = traited.functions.get(position);
        let wanted = wanted.ok_or(Problem::Broken("a function of a trait"))?;
        let count = self.signature(member.wanted)?.parameters.len();
        let mut code = Code::new(self);
        let itself = code.add_local("closure", Class::Number)?;
        let object = code.add_local("evidence", Class::Object)?;
        let forwarded = forwarded_parameters(&mut code, wanted, count)?;
        let mut field = traited.functions.len() + implementation.required.len();
        if !implementation.types.is_empty() {
            field += 1 + implementation.types.len();
        }
        let mut bits = None;
        let mut own_texts = Vec::new();
        if !implementation.type_parameters.is_empty() {
            bits = Some(code.let_local("types", Class::Number, field_of(object, field)?)?);
            field += 1;
            let first = u32::try_from(field).map_err(|_| Problem::Broken("many fields"))?;
            let (texts, next) = parameters::read_texts(&mut code, implementation, object, first)?;
            own_texts = texts;
            field = usize::try_from(next).map_err(|_| Problem::Broken("many fields"))?;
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
                let mut scope = chosen::widen(&mut code, parameters, bits, given)?;
                scope.texts.extend(own_texts);
                scope
            }
            None => TypeScope::default(),
        };
        let given = Given {
            evidence: &evidence,
            needs: &needs,
            own: Some(object),
            types: &scope,
        };
        let forwarding = Forwarding::new(&given, &member.used, &forwarded, implementation, wanted);
        let result = forward(&mut code, &forwarding)?;
        code.add(Statement::Return(result));
        let parameters = entry_parameters(itself, object, &forwarded);
        let name = format!("{}.{}", implementation.name, member.name);
        let member_of = code.context().handled_member(member.wanted)?;
        let convention = member_of.map_or(Convention::Code, Convention::Member);
        code.define_as(convention, id, name, parameters)
    }

    /// The code of a function of a trait as a value: it captures the object of the evidence and
    /// the rest of the `hidden` values that a call passes, then the keys of handlers, and calls the closure in the
    /// object.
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
        arguments.extend(looked_up(
            &mut code,
            wanted,
            [itself, handlers],
            hidden + 1,
        )?);
        let evidence = arguments.len();
        for field in 1..=hidden {
            arguments.push(code.let_local("captured", Class::Number, field_of(itself, field)?)?);
        }
        let object = *arguments
            .get(evidence)
            .ok_or(Problem::Broken("a function of a trait without evidence"))?;
        let member = code.let_local("member", Class::Number, field_of(object, position)?)?;
        mark_member(&mut code, member, wanted)?;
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
    let mut own = Vec::new();
    for effect in code.context().direct.of(wanted.id).to_vec() {
        own.push(effects::borrowed(code, &effect)?);
    }
    let mut types = None;
    if wanted.type_parameters.len() > 1 {
        types = Some(code.add_local("types", Class::Number)?);
    }
    let mut texts = Vec::new();
    for position in code.context().type_texts.of(wanted.id).to_vec() {
        let local = code.add_local("text", Class::Object)?;
        texts.push(OwnText { position, local });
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
        own,
        types,
        texts,
        evidence,
        parameters,
    })
}

/// The parameters of the closure for a function of an implementation.
fn entry_parameters(itself: LocalId, object: LocalId, forwarded: &Forwarded) -> Vec<LocalId> {
    let mut parameters = vec![itself, forwarded.handlers];
    parameters.extend(forwarded.own.iter().map(|own| own.local));
    parameters.push(object);
    parameters.extend(forwarded.types);
    parameters.extend(forwarded.texts.iter().map(|text| text.local));
    parameters.extend(forwarded.evidence.iter().copied());
    parameters.extend(forwarded.parameters.iter().copied());
    parameters
}

/// What the closure for a function of an implementation forwards to it.
pub(super) struct Forwarding<'caller, 'given> {
    pub(super) given: &'caller Given<'given>,
    pub(super) used: &'caller Used,
    pub(super) forwarded: &'caller Forwarded,
    pub(super) implementation: &'caller Implementation,
    pub(super) wanted: &'caller TraitFunction,
}

impl<'caller, 'given> Forwarding<'caller, 'given> {
    fn new(
        given: &'caller Given<'given>,
        used: &'caller Used,
        forwarded: &'caller Forwarded,
        implementation: &'caller Implementation,
        wanted: &'caller TraitFunction,
    ) -> Self {
        Self {
            given,
            used,
            forwarded,
            implementation,
            wanted,
        }
    }
}

/// Calls the function that a member of an implementation uses, and gives back its result.
fn forward(code: &mut Code<'_, '_>, forwarding: &Forwarding<'_, '_>) -> Lowered<LocalId> {
    let Forwarding {
        given,
        used,
        forwarded,
        ..
    } = *forwarding;
    if used.member.is_some() {
        return forward_to_member(code, forwarding);
    }
    let function = code.context().code(used.function);
    let function = function.ok_or(Problem::NotYet(Feature::ForeignCode))?;
    let mut arguments = type_arguments(code, given, used, forwarded)?;
    for evidence in &used.evidence {
        arguments.push(objects::make(code, given, evidence)?);
    }
    arguments.extend(forwarded.evidence.iter().copied());
    if !types::effects_of(&function.body.effects)?.is_empty() {
        arguments.push(forwarded.handlers);
        arguments.extend(forwarded_handlers(code, used.function, forwarded)?);
    }
    arguments.extend(forwarded.parameters.iter().copied());
    let called = code.context().function(used.function)?;
    let class = implementation_result_class(code.context(), forwarding)?;
    let result = code.let_local(
        "result",
        class,
        Value::Call(called, arguments, Taken::NOTHING),
    )?;
    if !types::effects_of(&function.body.effects)?.is_empty() {
        pass_on_stop(code)?;
    }
    Ok(result)
}

/// The handlers that a function of an implementation gets as arguments of their own. The function of the trait has one
/// version of each of these effects, and so has the implementation (`direct.rs`).
fn forwarded_handlers(
    code: &mut Code<'_, '_>,
    called: ItemId,
    forwarded: &Forwarded,
) -> Lowered<Vec<LocalId>> {
    let effects = code.context().direct.of(called).iter();
    let handlers = effects.map(|effect| {
        let mut given = forwarded.own.iter();
        let found = given.find(|own| effects::id_of(&own.effect) == effects::id_of(effect));
        found.map(|own| own.local).ok_or(Problem::Broken(
            "a function of an implementation needs a handler that its trait does not pass",
        ))
    });
    handlers.collect()
}

/// In the code of a function as a value: looks up the handlers that the function `called` gets. The keys that depend on
/// type parameters are what the closure captured from the field `first` on.
pub(crate) fn looked_up(
    code: &mut Code<'_, '_>,
    called: ItemId,
    [itself, handlers]: [LocalId; 2],
    first: usize,
) -> Lowered<Vec<LocalId>> {
    let mut found = Vec::new();
    let mut field = first;
    for effect in code.context().direct.of(called).to_vec() {
        let key = if statics::has_parameter(&effect) {
            let key = code.let_local("key", Class::Number, field_of(itself, field)?)?;
            field += 1;
            key
        } else {
            let key = code.context().effect_key(&effect)?;
            code.let_local("key", Class::Number, Value::Static(key))?
        };
        found.push(effects::look_up(code, &effect, handlers, key)?);
    }
    Ok(found)
}

/// A local with the static closure for a function of an implementation, which implements `wanted`.
pub(crate) fn closure_of<'core>(
    builder: &mut impl Builder<'core>,
    closure: StaticId,
    wanted: ItemId,
) -> Lowered<LocalId> {
    let member = builder.let_local("member", Class::Object, Value::Static(closure))?;
    mark_member(builder, member, wanted)?;
    Ok(member)
}

/// Notes that a local has the closure for a function of a trait, if that gets handlers.
pub(crate) fn mark_member<'core>(
    builder: &mut impl Builder<'core>,
    local: LocalId,
    wanted: ItemId,
) -> Lowered<()> {
    if let Some(member) = builder.context().handled_member(wanted)? {
        builder.mark(local, Holds::Member(member));
    }
    Ok(())
}

/// The text of a type argument that comes from the implementation, at `position` among the type
/// parameters of `function`: the text of a type, or the mark of a row variable.
fn implementation_text(
    code: &mut Code<'_, '_>,
    given: &Given<'_>,
    called: (&CoreFunction, usize),
    ty: &Ty,
) -> Lowered<LocalId> {
    let (function, position) = called;
    let Ty::Row(_) = ty else {
        return effects::text_of(code, ty, given.types);
    };
    let name = function.type_parameters.get(position);
    let name = name.ok_or(Problem::Broken("a type parameter is missing"))?;
    effects::mark_argument(code, &given.types.texts, (function.id, name), ty)
}

/// Calls the function of a trait that a member of an implementation uses: an `opaque` type uses
/// the implementation of the type inside (MOD-17).
fn forward_to_member(code: &mut Code<'_, '_>, forwarding: &Forwarding<'_, '_>) -> Lowered<LocalId> {
    let Forwarding {
        given,
        used,
        forwarded,
        ..
    } = *forwarding;
    let first = used.evidence.first();
    let first = first.ok_or(Problem::Broken("a function of a trait without evidence"))?;
    let object = objects::make(code, given, first)?;
    let (_, position) = code.context().member(used.function)?;
    let member = code.let_local("member", Class::Number, field_of(object, position)?)?;
    mark_member(code, member, used.function)?;
    let mut arguments = vec![forwarded.handlers];
    arguments.extend(forwarded_handlers(code, used.function, forwarded)?);
    arguments.push(object);
    arguments.extend(forwarded.types);
    arguments.extend(forwarded.texts.iter().map(|text| text.local));
    arguments.extend(forwarded.evidence.iter().copied());
    arguments.extend(forwarded.parameters.iter().copied());
    let value = Value::CallClosure(member, arguments);
    let class = implementation_result_class(code.context(), forwarding)?;
    let result = code.let_local("result", class, value)?;
    pass_on_stop(code)?;
    Ok(result)
}

/// The word with the bits of the type parameters of the function that a member of an
/// implementation uses, if it has any, and the texts of those that it needs as text.
fn type_arguments(
    code: &mut Code<'_, '_>,
    given: &Given<'_>,
    used: &Used,
    forwarded: &Forwarded,
) -> Lowered<Vec<LocalId>> {
    let function = code.context().code(used.function);
    let function = function.ok_or(Problem::NotYet(Feature::ForeignCode))?;
    let mut arguments = Vec::new();
    if !function.type_parameters.is_empty() {
        let mut bits = Vec::new();
        for ty in &used.types {
            bits.push(code.context().type_bit(ty, given.types)?);
        }
        let own = function
            .type_parameters
            .len()
            .saturating_sub(used.types.len());
        for own in 1..=own {
            let types = forwarded
                .types
                .ok_or(Problem::Broken("no type parameters"))?;
            let bit = u32::try_from(own).map_err(|_| Problem::Broken("many"))?;
            bits.push(TypeBit::From { types, bit });
        }
        arguments.push(code.let_local("types", Class::Number, Value::Types(bits))?);
    }
    for position in code.context().type_texts.of(used.function).to_vec() {
        if let Some(ty) = used.types.get(position) {
            arguments.push(implementation_text(code, given, (function, position), ty)?);
            continue;
        }
        let own = position.saturating_sub(used.types.len()) + 1;
        let text = forwarded.texts.iter().find(|text| text.position == own);
        let text = text.ok_or(Problem::Broken("the text of a type parameter of a trait"))?;
        arguments.push(text.local);
    }
    // An object of evidence has no texts of rows.
    if !code.context().type_texts.rows_of(used.function).is_empty() {
        return Err(Problem::NotYet(Feature::EffectOfTypeParameter));
    }
    Ok(arguments)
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
            hidden.push(
                self.assign("types", Ty::Unit, Value::Types(bits))?
                    .local()?,
            );
        }
        for position in self.context.type_texts.of(wanted.id).to_vec() {
            let called = (wanted.id, wanted.type_parameters.as_slice());
            hidden.push(self.type_argument(called, used, position)?);
        }
        for evidence in own {
            hidden.push(self.evidence(evidence)?);
        }
        Ok(hidden)
    }

    /// A function of a trait as a value: a closure that captures the evidence.
    pub(crate) fn member_value(&mut self, used: &Used, ty: Ty) -> Lowered<Valued> {
        let mut captured = self.member_hidden(used)?;
        let adapter = self.context.member_adapter(used.function, captured.len())?;
        captured.extend(self.captured_keys(used)?);
        self.assign("function", ty, Value::Closure(adapter, captured))
    }
}
