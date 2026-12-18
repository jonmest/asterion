//! Copies a type from one declaration into another.

use asterion_span::{Arena, NodeId};

use super::written::{EffectRef, FunctionType, Row, TypeId, TypeRef};
use crate::code::tree::Located;

/// Where a copy goes, and what stands for the type parameters of the copied type.
pub struct Target<'types> {
    /// The types of the declaration that gets the copy.
    pub types: &'types mut Arena<Located<TypeRef>>,
    /// The types in `types` that replace the type parameters, by their position.
    pub arguments: &'types [TypeId],
    /// The place that every copied type gets.
    pub node: NodeId,
}

/// Copies the type `ty` of `from`. `None` if a type parameter has no argument, or if the type
/// cannot be written with the arguments.
pub fn copy_type(
    to: &mut Target<'_>,
    from: &Arena<Located<TypeRef>>,
    ty: TypeId,
) -> Option<TypeId> {
    let mut all = |types: &[TypeId]| {
        let types = types.iter().map(|ty| copy_type(to, from, *ty));
        types.collect::<Option<Box<[TypeId]>>>()
    };
    let content = match &from[ty].content {
        TypeRef::Error(error) => TypeRef::Error(*error),
        TypeRef::Primitive(primitive) => TypeRef::Primitive(*primitive),
        TypeRef::Param(parameter) => return to.arguments.get(parameter.position()).copied(),
        TypeRef::Associated(parameter, name) => {
            let argument = *to.arguments.get(parameter.position())?;
            let TypeRef::Param(argument) = to.types[argument].content else {
                return None;
            };
            TypeRef::Associated(argument, *name)
        }
        // Only an implementation has a `Self`, and its types are not copied.
        TypeRef::Own(_) | TypeRef::Chosen(..) => return None,
        TypeRef::Named(item, arguments) => TypeRef::Named(*item, all(arguments)?),
        TypeRef::Array(element) => TypeRef::Array(copy_type(to, from, *element)?),
        TypeRef::WithModes(modes, inner) => {
            TypeRef::WithModes(modes.clone(), copy_type(to, from, *inner)?)
        }
        TypeRef::Tuple(parts) => TypeRef::Tuple(all(parts)?),
        TypeRef::Function(function) => TypeRef::Function(Box::new(FunctionType {
            parameters: all(&function.parameters)?.into_vec(),
            result: copy_type(to, from, function.result)?,
            effects: copy_row(to, from, &function.effects)?,
        })),
        TypeRef::Row(row) => TypeRef::Row(copy_row(to, from, row)?),
    };
    let node = to.node;
    Some(to.types.alloc(Located { content, node }))
}

/// Copies a row of `from`. A type parameter for further effects becomes the effects of its
/// argument.
pub fn copy_row(to: &mut Target<'_>, from: &Arena<Located<TypeRef>>, row: &Row) -> Option<Row> {
    let mut effects = Vec::new();
    for effect in &row.effects {
        effects.push(copy_effect(to, from, effect)?);
    }
    let mut variable = None;
    if let Some(parameter) = row.variable {
        let argument = *to.arguments.get(parameter.position())?;
        match &to.types[argument].content {
            TypeRef::Param(argument) => variable = Some(*argument),
            TypeRef::Row(more) => {
                effects.extend(more.effects.iter().cloned());
                variable = more.variable;
            }
            TypeRef::Error(_)
            | TypeRef::Primitive(_)
            | TypeRef::Array(_)
            | TypeRef::Named(..)
            | TypeRef::Associated(..)
            | TypeRef::Own(_)
            | TypeRef::Chosen(..)
            | TypeRef::Tuple(_)
            | TypeRef::Function(_)
            | TypeRef::WithModes(..) => return None,
        }
    }
    Some(Row {
        effects: effects.into(),
        variable,
        error: row.error,
    })
}

/// Copies one effect of a row of `from`.
pub fn copy_effect(
    to: &mut Target<'_>,
    from: &Arena<Located<TypeRef>>,
    effect: &EffectRef,
) -> Option<EffectRef> {
    let arguments = effect.arguments.iter();
    let arguments = arguments.map(|ty| copy_type(to, from, *ty));
    Some(EffectRef {
        effect: effect.effect,
        arguments: arguments.collect::<Option<_>>()?,
        node: to.node,
    })
}
