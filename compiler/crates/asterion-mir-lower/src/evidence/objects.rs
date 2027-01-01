//! Evidence: the objects that say how a type implements a trait. Generic code gets them as
//! arguments, as on JavaScript (TYP-31).
//!
//! The object of an implementation has, in this order: a closure for each function of the trait,
//! in the order of the trait; the objects of the traits that the trait requires, in the order of
//! its declaration (TYP-36); a word with a bit for each type that the implementation chooses, in the
//! order of the trait, if it chooses any (TYP-34), and after it the text of each of these types in
//! the same order, for the keys of handlers (EFF-07); a word with a bit for each type parameter of
//! the implementation, if it has any, and after it the text of each type parameter whose text a
//! function of the implementation needs (`evidence/parameters.rs`); and the objects for its needs. The word of the chosen types
//! sits right after the objects of the required traits, so that code that knows only the trait
//! finds it, and the texts sit right after the word. An object whose parts are all known before
//! the program runs is static. The others are made where they are needed, and counted like any other object.
//!
//! The closure of a function of the trait gets itself, the handlers, those that the functions of all
//! implementations get as arguments of their own (`effects/direct.rs`), the object, a word with the
//! bits of all type parameters of the function if it has its own (TYP-35), the text of each type
//! parameter of the function whose text an implementation needs, the evidence for its own needs,
//! and its parameters. It finds what the implementation got in the object, so an object
//! never refers to itself.

use asterion_core::{Evidence, Implementation, Ty};
use asterion_span::ItemId;

use crate::effects;
use crate::evidence::builder::Builder;
use crate::evidence::chosen::Passed;
use crate::evidence::members;
use crate::evidence::parameters;
use crate::problem::{Feature, Lowered, Problem};
use crate::statics;
use crate::type_words::layout::Layout;
use crate::types::TypeScope;
use asterion_mir::Value;
use asterion_mir::{Class, LocalId, StaticId};

/// The evidence that code can refer to.
pub(crate) struct Given<'given> {
    /// The object for each need of the function or implementation.
    pub(crate) evidence: &'given [LocalId],
    /// The trait of each need.
    pub(crate) needs: &'given [ItemId],
    /// The object of the implementation around the code, if there is one.
    pub(crate) own: Option<LocalId>,
    /// The type parameters.
    pub(crate) types: &'given TypeScope,
}

/// The local with the object that evidence stands for. It is a parameter of the function, or a
/// local that the function owns.
pub(crate) fn make<'core>(
    builder: &mut impl Builder<'core>,
    given: &Given<'_>,
    evidence: &Evidence,
) -> Lowered<LocalId> {
    match evidence {
        Evidence::Parameter { position, path } => {
            let start = given.evidence.get(*position).copied();
            let mut object = start.ok_or(Problem::Broken("evidence that the code does not get"))?;
            let of = given.needs.get(*position).copied();
            let mut of = of.ok_or(Problem::Broken("evidence without a trait"))?;
            for next in path {
                let field = builder.context().required_field(of, *next)?;
                let value = Value::Field(object, field);
                object = builder.let_local("required", Class::Object, value)?;
                of = *next;
            }
            Ok(object)
        }
        Evidence::Own => given.own.ok_or(Problem::Broken(
            "the own implementation outside of an implementation",
        )),
        Evidence::Implementation { .. } if is_known(evidence) => {
            let object = builder.context().static_evidence(evidence)?;
            builder.let_local("evidence", Class::Object, Value::Static(object))
        }
        Evidence::Implementation {
            id,
            types,
            evidence,
        } => {
            let implementation = builder.context().implementation(*id)?;
            let shape =
                builder
                    .context()
                    .implementation_shape(implementation, types, given.types)?;
            let mut fields = Vec::new();
            for (position, of) in implementation.functions.iter().enumerate() {
                let closure = builder
                    .context()
                    .member_closure(*id, position, shape.clone())?;
                fields.push(members::closure_of(builder, closure, of.wanted)?);
            }
            for required in &implementation.required {
                let arguments = Arguments { types, evidence };
                let found = builder
                    .context()
                    .resolve(&required.evidence, *id, &arguments)?;
                fields.push(make(builder, given, &found)?);
            }
            if !implementation.types.is_empty() {
                let arguments = Arguments { types, evidence };
                fields.push(chosen_bits(builder, given, implementation, &arguments)?);
                fields.extend(chosen_texts(builder, given, implementation, &arguments)?);
            }
            if !implementation.type_parameters.is_empty() {
                fields.extend(parameters::make_fields(
                    builder,
                    given,
                    implementation,
                    types,
                )?);
            }
            for need in evidence {
                fields.push(make(builder, given, need)?);
            }
            let value = Value::New { tag: 0, fields };
            builder.let_local("evidence", Class::Object, value)
        }
    }
}

/// The locals with the text of each type that an implementation chooses.
fn chosen_texts<'core>(
    builder: &mut impl Builder<'core>,
    given: &Given<'_>,
    implementation: &Implementation,
    arguments: &Arguments<'_>,
) -> Lowered<Vec<LocalId>> {
    let passed = Passed {
        names: &implementation.type_parameters,
        types: arguments.types,
        needs: &implementation.needs,
        evidence: arguments.evidence,
    };
    let mut texts = Vec::new();
    for chosen in &implementation.types {
        if !builder.context().type_texts.is_chosen() {
            let empty = builder.context().text("")?;
            texts.push(builder.let_local("text", Class::Object, Value::Static(empty))?);
            continue;
        }
        let ty = builder.context().passed(&chosen.ty, &passed)?;
        texts.push(effects::text_of(builder, &ty, given.types)?);
    }
    Ok(texts)
}

/// The local with the word that has a bit for each type that an implementation chooses.
fn chosen_bits<'core>(
    builder: &mut impl Builder<'core>,
    given: &Given<'_>,
    implementation: &Implementation,
    arguments: &Arguments<'_>,
) -> Lowered<LocalId> {
    let passed = Passed {
        names: &implementation.type_parameters,
        types: arguments.types,
        needs: &implementation.needs,
        evidence: arguments.evidence,
    };
    let mut bits = Vec::new();
    for chosen in &implementation.types {
        let ty = builder.context().passed(&chosen.ty, &passed)?;
        bits.push(builder.context().type_bit(&ty, given.types)?);
    }
    builder.let_local("chosen", Class::Number, Value::Types(bits))
}

/// Whether evidence is known before the program runs: it depends on no type parameter.
fn is_known(evidence: &Evidence) -> bool {
    match evidence {
        Evidence::Parameter { .. } | Evidence::Own => false,
        Evidence::Implementation {
            types, evidence, ..
        } => !types.iter().any(statics::has_parameter) && evidence.iter().all(is_known),
    }
}

/// What the type parameters and needs of an implementation stand for.
pub(crate) struct Arguments<'arguments> {
    pub(super) types: &'arguments [Ty],
    pub(super) evidence: &'arguments [Evidence],
}

/// A static object that was made for evidence.
pub(crate) struct Made {
    pub(super) evidence: Evidence,
    pub(super) object: StaticId,
}

/// The closure of a function of an implementation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Entry {
    /// The implementation.
    pub(crate) implementation: ItemId,
    /// The position of the function in it.
    pub(crate) position: usize,
    /// The layouts of the type parameters of the implementation, if they are known now.
    pub(crate) shape: Option<Box<[Layout]>>,
}

/// The error for a program with more of something than fits.
pub(super) fn many() -> Problem {
    Problem::NotYet(Feature::LargeProgram)
}
