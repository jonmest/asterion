//! The type parameters of an implementation as text, for the keys of handlers (EFF-07).
//!
//! A function of an implementation can have effects that mention a type parameter of the
//! implementation, such as `does Fail[T]`. The code that calls it from the closure in the object of
//! evidence needs the text of what `T` stands for, so the object has it: after the word with the
//! bits of the type parameters there is the text of each type parameter that some function of the
//! implementation needs as text, in the order of the type parameters. For a row variable, as in
//! `impl[E] Doubled for Job[E]`, it is the mark under which the handlers of the row are found
//! (EFF-30), as for a function.

use asterion_core::{Implementation, Ty};

use crate::lower::context::Context;
use crate::lower::effects;
use crate::lower::evidence::builder::Builder;
use crate::lower::evidence::objects::Given;
use crate::lower::types::TypeText;
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{Class, LocalId, StaticId};
use crate::values::Value;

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
                effects::mark_text(implementation.id, name)
            } else {
                ty.to_string()
            };
            texts.push(self.text(&text)?);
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
            .ok_or(Problem::NotYet(Feature::LargeObject))?;
    }
    Ok((texts, field))
}
