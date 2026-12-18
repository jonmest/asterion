//! What a type parameter is used as: a type, or effects.

use asterion_resolve::{ParamId, Signature, SignatureKind, TypeRef};

/// Whether a type parameter stands for effects, which depends on how it is used (EFF-38). Those of
/// the trait or implementation around a function always stand for types.
pub(crate) fn is_row(signature: &Signature, parameter: ParamId) -> bool {
    let outer = signature
        .enclosing
        .map_or(0, |enclosing| enclosing.generics);
    if parameter.position() < outer {
        return false;
    }
    let own = match &signature.kind {
        SignatureKind::Function(function) => function.effects.variable,
        SignatureKind::Type(..)
        | SignatureKind::Effect(_)
        | SignatureKind::Const(_)
        | SignatureKind::Trait(_)
        | SignatureKind::Impl(_)
        | SignatureKind::Test
        | SignatureKind::EffectName(_)
        | SignatureKind::Unsupported => None,
    };
    let mut types = signature.types.iter();
    own == Some(parameter)
        || types.any(|(_, ty)| {
            matches!(&ty.content, TypeRef::Function(function)
                if function.effects.variable == Some(parameter))
        })
}

/// Whether a type parameter is used as a type.
pub(crate) fn is_type(signature: &Signature, parameter: ParamId) -> bool {
    let mut types = signature.types.iter();
    types.any(|(_, ty)| {
        let used = &ty.content;
        matches!(used, TypeRef::Param(used) | TypeRef::Associated(used, _) if *used == parameter)
    })
}

pub(crate) fn has_row_parameters(signature: &Signature) -> bool {
    let mut parameters = (0..signature.generics.len()).map(ParamId::new);
    parameters.any(|parameter| is_row(signature, parameter))
}
