//! Declarations with a type or an effect that could not be found.

use asterion_diag::ErrorReported;

use crate::code::tree::{Body, Expr};
use crate::signature::{Signature, SignatureKind};
use crate::types::TypeRef;

impl Body {
    /// The first mistake in the names of the code, which was reported.
    #[must_use]
    pub fn error(&self) -> Option<ErrorReported> {
        let mut expressions = self.expressions.iter();
        expressions.find_map(|(_, expression)| {
            let Expr::Error(error) = expression.content else {
                return None;
            };
            Some(error)
        })
    }
}

impl Signature {
    /// A mistake in its types or effects, which was reported.
    #[must_use]
    pub fn error(&self) -> Option<ErrorReported> {
        let mut types = self.types.iter();
        let in_types = types.find_map(|(_, ty)| match &ty.content {
            TypeRef::Error(error) => Some(*error),
            TypeRef::Function(function) => function.effects.error,
            TypeRef::Row(row) => row.error,
            TypeRef::Primitive(_)
            | TypeRef::Array(_)
            | TypeRef::Named(..)
            | TypeRef::Param(_)
            | TypeRef::Associated(..)
            | TypeRef::Own(_)
            | TypeRef::Chosen(..)
            | TypeRef::Tuple(_)
            | TypeRef::WithModes(..) => None,
        });
        let row = match &self.kind {
            SignatureKind::Function(function) => function.effects.error,
            SignatureKind::Type(..)
            | SignatureKind::Const(_)
            | SignatureKind::Test
            | SignatureKind::Effect(_)
            | SignatureKind::Trait(_)
            | SignatureKind::TraitName(_)
            | SignatureKind::Impl(_)
            | SignatureKind::EffectName(_)
            | SignatureKind::Unsupported => None,
        };
        in_types.or(row)
    }
}
