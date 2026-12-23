//! The types that implementations choose, as far as the native target cares: whether they are
//! objects (TYP-34).
//!
//! The object of an implementation has a word with a bit for each type that it chooses, in the
//! order of the trait, after the objects of the required traits, and after the word the text of
//! each of these types in the same order (for the keys of handlers, EFF-07). A function that has
//! evidence for a need reads these when it starts and puts the bits behind those of its type
//! parameters and the texts with those of its type parameters, so that the code asks about
//! `I.Item` like about a type parameter, and closures that capture them take them along.

use asterion_core::{Associated, Clause, Evidence, Need, Ty, Used};
use asterion_span::ItemId;

use crate::code::function::Lowering;
use crate::context::Context;
use crate::evidence::builder::Builder;
use crate::evidence::objects::{self, Given};
use crate::problem::{Feature, Lowered, Problem};
use crate::types::{self, Names, TypeScope, TypeText};
use asterion_mir::{Class, LocalId};
use asterion_mir::{TypeBit, Value};

/// A type that the evidence of a need chooses.
struct Wanted {
    /// How the code writes it.
    key: Associated,
    /// The position of the need.
    need: usize,
    /// The position of the type among those of its trait.
    position: usize,
}

/// The position of the word with the bits of the chosen types in the object of evidence of a
/// trait, which is after its functions and the objects of the traits that it requires.
pub(crate) fn word_field(functions: usize, required: usize) -> Lowered<u32> {
    u32::try_from(functions + required).map_err(|_| Problem::NotYet(Feature::LargeProgram))
}

/// The scope of a function that gets `bits` for its type parameters and evidence for `needs`: the
/// bits are extended by those of the types that the evidence chooses, and `texts` has the text of
/// each of them.
pub(crate) fn widen<'core>(
    builder: &mut impl Builder<'core>,
    parameters: Vec<String>,
    bits: LocalId,
    given: (&[LocalId], &[Need]),
) -> Lowered<TypeScope> {
    let (evidence, needs) = given;
    let mut wanted = Vec::new();
    for (need, found) in needs.iter().enumerate() {
        let name = parameters
            .get(found.parameter)
            .ok_or(Problem::Broken("a need without a type parameter"))?;
        collect(builder, name, (need, &[found.of]), &mut wanted)?;
    }
    if wanted.is_empty() {
        return Ok(TypeScope {
            names: Names {
                parameters,
                ..Names::default()
            },
            bits: Some(bits),
            ..TypeScope::default()
        });
    }
    let own = u32::try_from(parameters.len()).map_err(|_| Problem::Broken("many"))?;
    let mut all: Vec<_> = (0..own)
        .map(|bit| TypeBit::From { types: bits, bit })
        .collect();
    if all.len() + wanted.len() > 64 {
        return Err(Problem::NotYet(Feature::ManyTypeParameters));
    }
    let scope = TypeScope::default();
    let traits: Vec<_> = needs.iter().map(|need| need.of).collect();
    let given = Given {
        evidence,
        needs: &traits,
        own: None,
        types: &scope,
    };
    let mut loaded = Vec::new();
    let mut chosen = Vec::new();
    let mut texts = Vec::new();
    for found in wanted {
        let at = word_of(builder, &given, &found, &mut loaded)?;
        let position = u32::try_from(found.position).map_err(|_| Problem::Broken("many"))?;
        all.push(TypeBit::From {
            types: at.word,
            bit: position,
        });
        let field = text_field(at.field, found.position)?;
        let local = builder.let_local("text", Class::Object, Value::Field(at.object, field))?;
        let name = Ty::Associated(found.key.clone()).to_string();
        texts.push(TypeText { name, local });
        chosen.push(found.key);
    }
    let wide = builder.let_local("types", Class::Number, Value::Types(all))?;
    Ok(TypeScope {
        names: Names {
            parameters,
            chosen,
            fixed: Vec::new(),
        },
        bits: Some(wide),
        texts,
        rows: Vec::new(),
    })
}

impl Lowering<'_, '_> {
    /// In a clause, after its own type parameters and evidence are in the scope: the types that
    /// the bounds of those type parameters fix, and the types that their evidence chooses, such as
    /// `I.Item`, which are asked about like type parameters. Their bits and texts go behind
    /// those that the scope has.
    pub(crate) fn widen_clause(&mut self, clause: &Clause) -> Lowered<()> {
        self.scope.names.fixed.extend(clause.fixed.iter().cloned());
        let mut wanted = Vec::new();
        let needs = clause.evidence.iter().zip(&clause.traits);
        for ((position, of), owner) in needs.zip(&clause.owners) {
            let name = clause.type_parameters.get(*owner);
            let name = name.ok_or(Problem::Broken("a need without a type parameter"))?;
            collect(self, name, (*position, &[*of]), &mut wanted)?;
        }
        let Some(types) = self.scope.bits.filter(|_| !wanted.is_empty()) else {
            return Ok(());
        };
        let before = self.scope.names.parameters.len() + self.scope.names.chosen.len();
        let mut all = Vec::new();
        for bit in 0..before {
            let bit = u32::try_from(bit).map_err(|_| Problem::Broken("many"))?;
            all.push(TypeBit::From { types, bit });
        }
        if all.len() + wanted.len() > 64 {
            return Err(Problem::NotYet(Feature::ManyTypeParameters));
        }
        let scope = TypeScope::default();
        let evidence = self.evidence.clone();
        let needs = self.needs.clone();
        let given = Given {
            evidence: &evidence,
            needs: &needs,
            own: None,
            types: &scope,
        };
        let mut loaded = Vec::new();
        for found in wanted {
            let at = word_of(self, &given, &found, &mut loaded)?;
            let bit = u32::try_from(found.position).map_err(|_| Problem::Broken("many"))?;
            all.push(TypeBit::From {
                types: at.word,
                bit,
            });
            let field = text_field(at.field, found.position)?;
            let local = self.let_local("text", Class::Object, Value::Field(at.object, field))?;
            let name = Ty::Associated(found.key.clone()).to_string();
            self.scope.texts.push(TypeText { name, local });
            self.scope.names.chosen.push(found.key);
        }
        let wide = self.let_local("types", Class::Number, Value::Types(all))?;
        self.scope.bits = Some(wide);
        Ok(())
    }
}

/// The position of the text of the chosen type at `position` in the object of evidence of a
/// trait, whose word of bits is at `word`.
pub(crate) fn text_field(word: u32, position: usize) -> Lowered<u32> {
    let position = u32::try_from(position).map_err(|_| Problem::NotYet(Feature::LargeProgram))?;
    Ok(word + 1 + position)
}

/// The word with the bits of the types of one trait that the evidence of a need chooses, and the
/// object that it is a field of.
#[derive(Clone, Copy)]
struct At {
    object: LocalId,
    field: u32,
    word: LocalId,
}

/// The word of a trait that evidence of a need has, as it is loaded.
struct Loaded {
    need: usize,
    path: Box<[ItemId]>,
    at: At,
}

/// The local with the word of the trait of a wanted type, which is loaded once.
fn word_of<'core>(
    builder: &mut impl Builder<'core>,
    given: &Given<'_>,
    found: &Wanted,
    loaded: &mut Vec<Loaded>,
) -> Lowered<At> {
    let known = loaded
        .iter()
        .find(|other| other.need == found.need && other.path == found.key.path);
    if let Some(known) = known {
        return Ok(known.at);
    }
    let rest = found.key.path.get(1..).unwrap_or_default();
    let evidence = Evidence::Parameter {
        position: found.need,
        path: rest.into(),
    };
    let object = objects::make(builder, given, &evidence)?;
    let last = found.key.path.last().copied();
    let last = last.ok_or(Problem::Broken("an empty path"))?;
    let declared = builder.context().traited(last)?;
    let field = word_field(declared.functions.len(), declared.required.len())?;
    let word = builder.let_local("chosen", Class::Number, Value::Field(object, field))?;
    let at = At {
        object,
        field,
        word,
    };
    loaded.push(Loaded {
        need: found.need,
        path: found.key.path.clone(),
        at,
    });
    Ok(at)
}

/// The types that a trait and the traits that it requires choose, for a type parameter.
fn collect<'core>(
    builder: &mut impl Builder<'core>,
    of: &str,
    from: (usize, &[ItemId]),
    found: &mut Vec<Wanted>,
) -> Lowered<()> {
    let (need, path) = from;
    let last = path.last().copied();
    let last = last.ok_or(Problem::Broken("an empty path"))?;
    let declared = builder.context().traited(last)?;
    for (position, name) in declared.types.iter().enumerate() {
        found.push(Wanted {
            key: Associated {
                of: of.to_owned(),
                path: path.into(),
                name: name.clone(),
            },
            need,
            position,
        });
    }
    for next in &declared.required {
        // A trait that two others require is asked once.
        if found
            .iter()
            .any(|other| other.key.path.last() == Some(next) && other.need == need)
        {
            continue;
        }
        let mut longer = path.to_vec();
        longer.push(*next);
        collect(builder, of, (need, &longer), found)?;
    }
    Ok(())
}

/// What a call, or the use of an implementation, passes for the type parameters of a function or
/// an implementation, and the evidence that it passes for their needs.
pub(crate) struct Passed<'passed> {
    /// The names of the type parameters.
    pub(crate) names: &'passed [String],
    /// The types for them.
    pub(crate) types: &'passed [Ty],
    /// What they have to implement.
    pub(crate) needs: &'passed [Need],
    /// The evidence for the needs.
    pub(crate) evidence: &'passed [Evidence],
}

impl Context<'_> {
    /// A type written for something with type parameters, with what is passed for them. A chosen
    /// type of a type parameter becomes the one of the type that is passed: a chosen type of a type
    /// parameter of the caller, or, if the implementation is known, the type that it chooses.
    pub(crate) fn passed(&self, ty: &Ty, passed: &Passed<'_>) -> Lowered<Ty> {
        let mut leaf = |ty: &Ty| -> Lowered<Option<Ty>> {
            match ty {
                Ty::Parameter(name) => {
                    let position = passed.names.iter().position(|other| other == name);
                    Ok(position.and_then(|at| passed.types.get(at)).cloned())
                }
                Ty::Associated(chosen) => {
                    let position = passed.names.iter().position(|other| *other == chosen.of);
                    match position {
                        Some(position) => self.chosen_passed(chosen, position, passed).map(Some),
                        None => Ok(None),
                    }
                }
                Ty::Integer(_)
                | Ty::Float(_)
                | Ty::Char
                | Ty::Bool
                | Ty::String
                | Ty::Unit
                | Ty::Never
                | Ty::Named { .. }
                | Ty::Array(_)
                | Ty::Tuple(_)
                | Ty::Function { .. }
                | Ty::Row(_)
                | Ty::Effect { .. } => Ok(None),
            }
        };
        types::rebuild(ty, &mut leaf)
    }

    /// The type that is passed for the chosen type `chosen` of the type parameter at `position`.
    fn chosen_passed(
        &self,
        chosen: &Associated,
        position: usize,
        passed: &Passed<'_>,
    ) -> Lowered<Ty> {
        let argument = passed.types.get(position);
        let argument = argument.ok_or(Problem::Broken("a type parameter without a type"))?;
        if let Ty::Parameter(name) = argument {
            let mut renamed = chosen.clone();
            renamed.of.clone_from(name);
            return Ok(Ty::Associated(renamed));
        }
        let first = chosen.path.first().copied();
        let index = passed
            .needs
            .iter()
            .position(|need| need.parameter == position && Some(need.of) == first);
        let index = index.ok_or(Problem::Broken("a chosen type without a need"))?;
        let mut found = passed.evidence.get(index).cloned();
        for next in chosen.path.iter().skip(1) {
            let evidence = found.ok_or(Problem::Broken("a type parameter without evidence"))?;
            found = Some(self.required_of(&evidence, *next)?);
        }
        let Some(Evidence::Implementation {
            id,
            types,
            evidence,
        }) = found
        else {
            return Err(Problem::NotYet(Feature::AssociatedType));
        };
        let implementation = self.implementation(id)?;
        let wanted = implementation
            .types
            .iter()
            .find(|ty| ty.name == chosen.name);
        let wanted = wanted.ok_or(Problem::Broken("an implementation without a chosen type"))?;
        let inner = Passed {
            names: &implementation.type_parameters,
            types: &types,
            needs: &implementation.needs,
            evidence: &evidence,
        };
        self.passed(&wanted.ty, &inner)
    }
}

impl<'core> Lowering<'_, 'core> {
    /// The type of a parameter or the result of a called function, with what the call passes.
    pub(crate) fn called_type(&self, ty: &Ty, used: &Used) -> Lowered<Ty> {
        let signature = self.context.signature(used.function)?;
        let passed = Passed {
            names: &signature.type_parameters,
            types: &used.types,
            needs: self.needs_of_called(used)?,
            evidence: &used.evidence,
        };
        let ty = self.context.passed(ty, &passed)?;
        Ok(types::fix(&ty, &self.scope.names.fixed))
    }

    /// What the type parameters of a called function have to implement.
    fn needs_of_called(&self, used: &Used) -> Lowered<&'core [Need]> {
        if used.member.is_none()
            && let Some(code) = self.context.code(used.function)
        {
            return Ok(&code.needs);
        }
        let (declared, position) = self.context.member(used.function)?;
        let function = declared.functions.get(position);
        let function = function.ok_or(Problem::Broken("a function of a trait"))?;
        Ok(&function.needs)
    }
}
