//! The type parameters of an implementation as text, for the keys of handlers (EFF-07).
//!
//! A function of an implementation can have effects that mention a type parameter of the
//! implementation, such as `does Fail[T]`. The code that calls it from the closure in the object of
//! evidence needs the text of what `T` stands for, so the object has it: after the word with the
//! bits of the type parameters there is the text of each type parameter that some function of the
//! implementation needs as text, in the order of the type parameters. For a row variable, as in
//! `impl[E] Doubled for Job[E]`, it is the mark under which the handlers of the row are found
//! (EFF-30), as for a function.

use asterion_core::{Implementation, Trait, TraitFunction, Ty};
use asterion_span::ItemId;

use crate::context::Context;
use crate::effects;
use crate::evidence::builder::Builder;
use crate::evidence::chosen;
use crate::evidence::objects::Given;
use crate::problem::{Feature, Lowered, Problem};
use crate::type_words::layout::{self, Layout};
use crate::types::{Names, TypeScope, TypeText};
use asterion_mir::Value;
use asterion_mir::{Class, LocalId, StaticId};

impl Context<'_> {
    /// The positions of the type parameters of an implementation whose text its object has.
    pub(crate) fn parameter_texts(&self, implementation: &Implementation) -> Vec<usize> {
        let names = implementation.type_parameters.iter().enumerate();
        let needed = names.filter(|(_, name)| {
            let members = implementation.functions.iter();
            members
                .filter(|member| member.used.member.is_none())
                .any(|member| {
                    let wanted = self.type_texts.of(member.used.function).iter();
                    let mut types = wanted.filter_map(|at| member.used.types.get(*at));
                    types.any(|ty| effects::mentions(ty, name))
                })
        });
        needed.map(|(position, _)| position).collect()
    }

    /// The static texts of the type parameters of an implementation that its object has.
    pub(crate) fn static_parameter_texts(
        &mut self,
        implementation: &Implementation,
        types: &[Ty],
    ) -> Lowered<Vec<StaticId>> {
        let mut texts = Vec::new();
        for position in self.parameter_texts(implementation) {
            let ty = types.get(position);
            let ty = ty.ok_or(Problem::Broken("a type parameter without a type"))?;
            let text = if let Ty::Row(_) = ty {
                let name = implementation.type_parameters.get(position);
                let name = name.ok_or(Problem::Broken("a type parameter is missing"))?;
                self.mark(implementation.id, name)?
            } else {
                self.text(&self.key_names.text(ty))?
            };
            texts.push(text);
        }
        Ok(texts)
    }
}

/// The locals with the text of the type parameters of an implementation that its object has, for
/// these types.
pub(crate) fn make_texts<'core>(
    builder: &mut impl Builder<'core>,
    given: &Given<'_>,
    implementation: &Implementation,
    types: &[Ty],
) -> Lowered<Vec<LocalId>> {
    let mut texts = Vec::new();
    for position in builder.context().parameter_texts(implementation) {
        let ty = types.get(position);
        let ty = ty.ok_or(Problem::Broken("a type parameter without a type"))?;
        let text = if let Ty::Row(_) = ty {
            let name = implementation.type_parameters.get(position);
            let name = name.ok_or(Problem::Broken("a type parameter is missing"))?;
            let called = (implementation.id, name.as_str());
            effects::mark_argument(builder, &given.types.texts, called, ty)?
        } else {
            effects::text_of(builder, ty, given.types)?
        };
        texts.push(text);
    }
    Ok(texts)
}

/// The locals with the word of bits and the texts of the type parameters of an implementation.
pub(crate) fn make_fields<'core>(
    builder: &mut impl Builder<'core>,
    given: &Given<'_>,
    implementation: &Implementation,
    types: &[Ty],
) -> Lowered<Vec<LocalId>> {
    let mut bits = Vec::new();
    for ty in types {
        bits.push(builder.context().type_bit(ty, given.types)?);
    }
    let mut fields = vec![builder.let_local("types", Class::Number, Value::Types(bits))?];
    fields.extend(make_texts(builder, given, implementation, types)?);
    Ok(fields)
}

/// Reads the texts of the type parameters from the object, starting at field `from`, and says
/// where the next field is.
pub(crate) fn read_texts<'core>(
    builder: &mut impl Builder<'core>,
    implementation: &Implementation,
    object: LocalId,
    from: u32,
) -> Lowered<(Vec<TypeText>, u32)> {
    let mut texts = Vec::new();
    let mut field = from;
    for position in builder.context().parameter_texts(implementation) {
        let name = implementation.type_parameters.get(position);
        let name = name.ok_or(Problem::Broken("a type parameter that is not there"))?;
        let local = builder.let_local("text", Class::Object, Value::Field(object, field))?;
        texts.push(TypeText {
            name: name.clone(),
            local,
        });
        field = field
            .checked_add(1)
            .ok_or(Problem::NotYet(Feature::LargeProgram))?;
    }
    Ok((texts, field))
}

/// The scope, evidence, and needs of a function of an implementation in the object of its
/// evidence.
pub(crate) struct MemberScope {
    pub(crate) scope: TypeScope,
    pub(crate) evidence: Vec<LocalId>,
    pub(crate) needs: Vec<ItemId>,
}

/// Reads what a function of an implementation finds in the object of its evidence, after its
/// own parameters and before the parameters of the trait function.
pub(crate) fn member_scope<'core>(
    builder: &mut impl Builder<'core>,
    implementation: &Implementation,
    traited: &Trait,
    object: LocalId,
) -> Lowered<MemberScope> {
    let mut field = traited.functions.len() + implementation.required.len();
    if !implementation.types.is_empty() {
        field += 1 + implementation.types.len();
    }
    let mut bits = None;
    let mut own_texts = Vec::new();
    if !implementation.type_parameters.is_empty() {
        let position = u32::try_from(field).map_err(|_| Problem::Broken("many fields"))?;
        bits = Some(builder.let_local("types", Class::Number, Value::Field(object, position))?);
        field += 1;
        let first = u32::try_from(field).map_err(|_| Problem::Broken("many fields"))?;
        let (texts, next) = read_texts(builder, implementation, object, first)?;
        own_texts = texts;
        field = usize::try_from(next).map_err(|_| Problem::Broken("many fields"))?;
    }
    let mut evidence = Vec::new();
    for _ in &implementation.needs {
        let position = u32::try_from(field).map_err(|_| Problem::Broken("many fields"))?;
        evidence.push(builder.let_local(
            "evidence",
            Class::Object,
            Value::Field(object, position),
        )?);
        field += 1;
    }
    let needs = implementation.needs.iter().map(|need| need.of).collect();
    let scope = match bits {
        Some(bits) => {
            let parameters = implementation.type_parameters.clone();
            let given = (&evidence[..], &implementation.needs[..]);
            let mut scope = chosen::widen(builder, parameters, bits, given)?;
            scope.texts.extend(own_texts);
            scope
        }
        None => TypeScope::default(),
    };
    Ok(MemberScope {
        scope,
        evidence,
        needs,
    })
}

/// The types of the parameters of a function of a trait for an implementation, with `Self` as
/// the implementation target.
pub(crate) fn member_parameter_types(
    context: &Context<'_>,
    implementation: &Implementation,
    wanted: &TraitFunction,
) -> Lowered<Vec<Ty>> {
    let signature = context.signature(wanted.id)?;
    let self_name = wanted
        .type_parameters
        .first()
        .or_else(|| signature.type_parameters.first())
        .ok_or(Problem::Broken("a trait function without its type"))?;
    let mut substitute = |ty: &Ty| -> Lowered<Option<Ty>> {
        match ty {
            Ty::Parameter(name) if name == self_name => Ok(Some(implementation.target.clone())),
            Ty::Associated(chosen) if chosen.of == *self_name => {
                let found = implementation
                    .types
                    .iter()
                    .find(|own| own.name == chosen.name);
                Ok(found.map(|own| own.ty.clone()))
            }
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Parameter(_)
            | Ty::Named { .. }
            | Ty::Array(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function { .. }
            | Ty::Row(_)
            | Ty::Effect { .. } => Ok(None),
        }
    };
    let mut parameters = Vec::with_capacity(signature.parameters.len());
    for parameter in &signature.parameters {
        parameters.push(parameter.rebuild(&mut substitute)?);
    }
    Ok(parameters)
}

/// The arguments of [`member_parameters`].
#[derive(Clone, Copy)]
pub(crate) struct MemberParameters<'values> {
    pub(crate) implementation: &'values Implementation,
    pub(crate) wanted: &'values TraitFunction,
    pub(crate) scope: &'values TypeScope,
    pub(crate) types_word: Option<LocalId>,
    pub(crate) parameter_types: &'values [Ty],
}

/// Adds the parameters of the closure of a function of an implementation, with the class and the
/// number of words that their types have for this implementation and the function's own type
/// parameters.
pub(crate) fn member_parameters<'core>(
    builder: &mut impl Builder<'core>,
    member: MemberParameters<'_>,
    locals: &mut Vec<LocalId>,
) -> Lowered<()> {
    let MemberParameters {
        implementation,
        wanted,
        scope,
        types_word,
        parameter_types,
    } = member;
    let mut names = implementation.type_parameters.clone();
    let mut fixed = Vec::with_capacity(
        implementation.type_parameters.len()
            + wanted.type_parameters.len().saturating_sub(1)
            + scope.names.chosen.len(),
    );
    for name in &implementation.type_parameters {
        fixed.push(layout::position_layout(
            &Ty::Parameter(name.clone()),
            scope,
        )?);
    }
    for (offset, name) in wanted.type_parameters.iter().skip(1).enumerate() {
        names.push(name.clone());
        let types = types_word.ok_or(Problem::Broken(
            "a function of a trait without the types of its own type parameters",
        ))?;
        let bit = u32::try_from(offset + 1).map_err(|_| Problem::Broken("many type parameters"))?;
        fixed.push(Layout::Dynamic(asterion_mir::TypeBit::From { types, bit }));
    }
    for chosen in &scope.names.chosen {
        fixed.push(layout::position_layout(
            &Ty::Associated(chosen.clone()),
            scope,
        )?);
    }
    let parameter_scope = TypeScope {
        names: Names {
            parameters: names,
            chosen: scope.names.chosen.clone(),
            fixed: scope.names.fixed.clone(),
        },
        fixed,
        texts: scope.texts.clone(),
        rows: scope.rows.clone(),
        ..TypeScope::default()
    };
    for ty in parameter_types {
        let layout = builder.context().layout_of(ty, &parameter_scope)?;
        let class = layout.class();
        for _ in 0..layout.words() {
            locals.push(builder.add_local("parameter", class)?);
        }
    }
    Ok(())
}
