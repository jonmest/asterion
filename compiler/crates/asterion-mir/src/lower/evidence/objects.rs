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
//! The closure of a function of the trait gets itself, the handlers, the object, a word with the
//! bits of all type parameters of the function if it has its own (TYP-35), the text of each type
//! parameter of the function whose text an implementation needs, the evidence for its own needs,
//! and its parameters. It finds what the implementation got in the object, so an object
//! never refers to itself.

use asterion_core::{Evidence, Implementation, Trait, Ty};
use asterion_span::ItemId;

use crate::lower::code::function::Lowering;
use crate::lower::context::Context;
use crate::lower::effects;
use crate::lower::evidence::chosen::Passed;
use crate::lower::evidence::parameters;
use crate::lower::statics;
use crate::lower::types::{self, TypeScope};
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{
    Block, Class, Convention, Function, FunctionId, Local, LocalId, Statement, Static, StaticField,
    StaticId,
};
use crate::values::Value;

/// What adds locals and statements to a function: the lowering of Core code, or [`Code`].
pub(crate) trait Builder<'core> {
    /// The whole program.
    fn context(&mut self) -> &mut Context<'core>;
    /// A new local.
    fn add_local(&mut self, name: &str, class: Class) -> Lowered<LocalId>;
    /// Adds a statement.
    fn add(&mut self, statement: Statement);

    /// A new local with a value.
    fn let_local(&mut self, name: &str, class: Class, value: Value) -> Lowered<LocalId> {
        let local = self.add_local(name, class)?;
        self.add(Statement::Let(local, value));
        Ok(local)
    }
}

impl<'core> Builder<'core> for Lowering<'_, 'core> {
    fn context(&mut self) -> &mut Context<'core> {
        self.context
    }

    fn add_local(&mut self, name: &str, class: Class) -> Lowered<LocalId> {
        self.local(name, class)
    }

    fn add(&mut self, statement: Statement) {
        self.emit(statement);
    }
}

/// A function that is not lowered from Core: its locals and statements.
pub(crate) struct Code<'context, 'core> {
    context: &'context mut Context<'core>,
    locals: Vec<Local>,
    statements: Vec<Statement>,
}

impl<'core> Builder<'core> for Code<'_, 'core> {
    fn context(&mut self) -> &mut Context<'core> {
        self.context
    }

    fn add_local(&mut self, name: &str, class: Class) -> Lowered<LocalId> {
        let id = LocalId(u32::try_from(self.locals.len()).map_err(|_| many())?);
        self.locals.push(Local {
            name: name.to_owned(),
            class,
        });
        Ok(id)
    }

    fn add(&mut self, statement: Statement) {
        self.statements.push(statement);
    }
}

impl<'context, 'core> Code<'context, 'core> {
    /// An empty function.
    pub(crate) fn new(context: &'context mut Context<'core>) -> Self {
        Code {
            context,
            locals: Vec::new(),
            statements: Vec::new(),
        }
    }

    /// Defines the function `id` with these parameters and the code so far.
    pub(crate) fn define(
        self,
        id: FunctionId,
        name: String,
        parameters: Vec<LocalId>,
    ) -> Lowered<()> {
        self.context.define(
            id,
            Function {
                name,
                convention: Convention::Code,
                parameters,
                locals: self.locals,
                body: Block(self.statements),
            },
        )
    }
}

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
            let mut fields = Vec::new();
            for position in 0..implementation.functions.len() {
                let member = builder.context().member_closure(*id, position)?;
                fields.push(builder.let_local("member", Class::Object, Value::Static(member))?);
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
    types: &'arguments [Ty],
    evidence: &'arguments [Evidence],
}

/// A static object that was made for evidence.
pub(crate) struct Made {
    evidence: Evidence,
    object: StaticId,
}

/// The closure of a function of an implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Entry {
    /// The implementation.
    pub(crate) implementation: ItemId,
    /// The position of the function in it.
    pub(crate) position: usize,
}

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

    /// The position of the object of `required` in an object of `of`, which requires it.
    fn required_field(&self, of: ItemId, required: ItemId) -> Lowered<u32> {
        let declared = self.traited(of)?;
        let position = declared
            .required
            .iter()
            .position(|other| *other == required);
        let position = position.ok_or(Problem::Broken("a trait that is not required"))?;
        u32::try_from(declared.functions.len() + position).map_err(|_| many())
    }

    /// Evidence inside of an implementation, with what the implementation got put in.
    fn resolve(
        &self,
        evidence: &Evidence,
        implementation: ItemId,
        arguments: &Arguments<'_>,
    ) -> Lowered<Evidence> {
        let names = &self.implementation(implementation)?.type_parameters;
        match evidence {
            Evidence::Parameter { position, path } => {
                let start = arguments.evidence.get(*position).cloned();
                let mut found = start.ok_or(Problem::Broken("evidence without an argument"))?;
                for next in path {
                    found = self.required_of(&found, *next)?;
                }
                Ok(found)
            }
            Evidence::Implementation {
                id,
                types,
                evidence,
            } => {
                let types = types
                    .iter()
                    .map(|ty| types::substitute(ty, names, arguments.types));
                let mut inner = Vec::new();
                for need in evidence {
                    inner.push(self.resolve(need, implementation, arguments)?);
                }
                Ok(Evidence::Implementation {
                    id: *id,
                    types: types.collect(),
                    evidence: inner.into(),
                })
            }
            Evidence::Own => Err(Problem::NotYet(Feature::RequiredTrait)),
        }
    }

    /// The evidence for a trait that the trait of other evidence requires.
    pub(crate) fn required_of(&self, evidence: &Evidence, required: ItemId) -> Lowered<Evidence> {
        match evidence {
            Evidence::Parameter { position, path } => {
                let mut path = path.to_vec();
                path.push(required);
                Ok(Evidence::Parameter {
                    position: *position,
                    path: path.into(),
                })
            }
            Evidence::Implementation {
                id,
                types,
                evidence,
            } => {
                let all = &self.implementation(*id)?.required;
                let found = all.iter().find(|other| other.of == required);
                let found = found.ok_or(Problem::Broken("a trait that is not required"))?;
                self.resolve(&found.evidence, *id, &Arguments { types, evidence })
            }
            Evidence::Own => Err(Problem::NotYet(Feature::RequiredTrait)),
        }
    }

    /// The static object for evidence that is known before the program runs.
    fn static_evidence(&mut self, evidence: &Evidence) -> Lowered<StaticId> {
        let made = self.evidence.iter().find(|made| made.evidence == *evidence);
        if let Some(made) = made {
            return Ok(made.object);
        }
        let Evidence::Implementation {
            id,
            types,
            evidence: needs,
        } = evidence
        else {
            return Err(Problem::Broken(
                "static evidence that depends on the caller",
            ));
        };
        let implementation = self.implementation(*id)?;
        let mut fields = Vec::new();
        for position in 0..implementation.functions.len() {
            fields.push(StaticField::Static(self.member_closure(*id, position)?));
        }
        for required in &implementation.required {
            let arguments = Arguments {
                types,
                evidence: needs,
            };
            let found = self.resolve(&required.evidence, *id, &arguments)?;
            fields.push(StaticField::Static(self.static_evidence(&found)?));
        }
        let passed = Passed {
            names: &implementation.type_parameters,
            types,
            needs: &implementation.needs,
            evidence: needs,
        };
        fields.extend(self.static_chosen(implementation, &passed)?);
        if !implementation.type_parameters.is_empty() {
            fields.push(StaticField::Number(self.static_bits(types)?));
            for text in self.static_parameter_texts(implementation, types)? {
                fields.push(StaticField::Static(text));
            }
        }
        for need in needs {
            fields.push(StaticField::Static(self.static_evidence(need)?));
        }
        // Making the fields can have made the same evidence, for a type that contains itself.
        let made = self.evidence.iter().find(|made| made.evidence == *evidence);
        if let Some(made) = made {
            return Ok(made.object);
        }
        let object = self.add_static(Static::Object {
            kind: asterion_abi::Kind::Fields,
            tag: 0,
            fields,
        })?;
        self.evidence.push(Made {
            evidence: evidence.clone(),
            object,
        });
        Ok(object)
    }

    /// The word with the bits of the types that an implementation chooses and their texts.
    fn static_chosen(
        &mut self,
        implementation: &Implementation,
        passed: &Passed<'_>,
    ) -> Lowered<Vec<StaticField>> {
        if implementation.types.is_empty() {
            return Ok(Vec::new());
        }
        let mut chosen = Vec::new();
        for found in &implementation.types {
            chosen.push(self.passed(&found.ty, passed)?);
        }
        let mut fields = vec![StaticField::Number(self.static_bits(&chosen)?)];
        for ty in &chosen {
            let text = if self.type_texts.is_chosen() {
                ty.to_string()
            } else {
                String::new()
            };
            fields.push(StaticField::Static(self.text(&text)?));
        }
        Ok(fields)
    }

    /// The word with a bit for each of these types, which depend on no type parameter.
    fn static_bits(&self, types: &[Ty]) -> Lowered<u64> {
        let mut word = 0;
        for (position, ty) in types.iter().enumerate() {
            let bit = match self.class(ty, &TypeScope::default())? {
                Class::Number => 0,
                Class::Object => 1,
                Class::Unknown { .. } => return Err(Problem::Broken("a type parameter")),
            };
            let position = u32::try_from(position).map_err(|_| many())?;
            word |= bit << position.min(63);
        }
        Ok(word)
    }

    /// The static closure for a function of an implementation.
    fn member_closure(&mut self, implementation: ItemId, position: usize) -> Lowered<StaticId> {
        let entry = Entry {
            implementation,
            position,
        };
        if let Some(found) = self.members.get(&entry) {
            return Ok(*found);
        }
        // The closure is known before its code is made: the code can need evidence of a type that
        // contains itself, which needs this closure again.
        let function = self.reserve()?;
        let closure = self.static_closure(function)?;
        self.members.insert(entry, closure);
        self.member_entry(entry, function)?;
        Ok(closure)
    }
}

/// The error for a program with more of something than fits.
fn many() -> Problem {
    Problem::NotYet(Feature::LargeObject)
}
