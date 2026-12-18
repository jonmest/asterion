//! Questions about the types in a signature: which type parameters they mention, and whether
//! other packages can name them.

use asterion_resolve::{ParamId, Row, Signature, TypeId, TypeRef};
use asterion_span::ItemId;

/// The type parameters of an implementation in the order in which they first appear in `target`,
/// followed by those that do not appear there.
pub(crate) fn parameter_order(signature: &Signature, target: TypeId) -> Vec<ParamId> {
    let mut order = Vec::new();
    collect_type_parameters(signature, target, &mut order);
    for position in 0..signature.generics.len() {
        remember_parameter(ParamId::new(position), &mut order);
    }
    order
}

/// Adds the type parameters in `ty` to `order` when they are not there yet.
fn collect_type_parameters(signature: &Signature, ty: TypeId, order: &mut Vec<ParamId>) {
    match &signature.types[ty].content {
        TypeRef::Error(_) | TypeRef::Primitive(_) => {}
        TypeRef::Named(_, arguments) => {
            for argument in arguments {
                collect_type_parameters(signature, *argument, order);
            }
        }
        TypeRef::Array(element) | TypeRef::Own(element) => {
            collect_type_parameters(signature, *element, order);
        }
        TypeRef::Param(parameter) | TypeRef::Associated(parameter, _) => {
            remember_parameter(*parameter, order);
        }
        TypeRef::Chosen(own, _, _) => collect_type_parameters(signature, *own, order),
        TypeRef::Tuple(parts) => {
            for part in parts {
                collect_type_parameters(signature, *part, order);
            }
        }
        TypeRef::WithModes(_, inner) => collect_type_parameters(signature, *inner, order),
        TypeRef::Function(function) => {
            for parameter in &function.parameters {
                collect_type_parameters(signature, *parameter, order);
            }
            collect_type_parameters(signature, function.result, order);
            collect_row_parameters(signature, &function.effects, order);
        }
        TypeRef::Row(row) => collect_row_parameters(signature, row, order),
    }
}

fn collect_row_parameters(signature: &Signature, row: &Row, order: &mut Vec<ParamId>) {
    for effect in &row.effects {
        for argument in &effect.arguments {
            collect_type_parameters(signature, *argument, order);
        }
    }
    if let Some(variable) = row.variable {
        remember_parameter(variable, order);
    }
}

fn remember_parameter(parameter: ParamId, order: &mut Vec<ParamId>) {
    if !order.contains(&parameter) {
        order.push(parameter);
    }
}

/// Whether other packages can name the type, because every named type and effect inside it is
/// public.
pub(crate) fn nameable_type(
    signature: &Signature,
    ty: TypeId,
    is_public: &dyn Fn(ItemId) -> bool,
) -> bool {
    match &signature.types[ty].content {
        TypeRef::Error(_) => false,
        TypeRef::Primitive(_) | TypeRef::Param(_) | TypeRef::Associated(..) => true,
        TypeRef::Array(element) | TypeRef::Own(element) | TypeRef::WithModes(_, element) => {
            nameable_type(signature, *element, is_public)
        }
        TypeRef::Named(item, arguments) => {
            is_public(*item)
                && arguments
                    .iter()
                    .all(|argument| nameable_type(signature, *argument, is_public))
        }
        TypeRef::Chosen(own, _, _) => nameable_type(signature, *own, is_public),
        TypeRef::Tuple(parts) => parts
            .iter()
            .all(|part| nameable_type(signature, *part, is_public)),
        TypeRef::Function(function) => {
            let parameters = &function.parameters;
            parameters
                .iter()
                .all(|parameter| nameable_type(signature, *parameter, is_public))
                && nameable_type(signature, function.result, is_public)
                && nameable_row(signature, &function.effects, is_public)
        }
        TypeRef::Row(row) => nameable_row(signature, row, is_public),
    }
}

fn nameable_row(signature: &Signature, row: &Row, is_public: &dyn Fn(ItemId) -> bool) -> bool {
    row.effects.iter().all(|effect| {
        is_public(effect.effect)
            && effect
                .arguments
                .iter()
                .all(|argument| nameable_type(signature, *argument, is_public))
    })
}
