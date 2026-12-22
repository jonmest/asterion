//! Declarations with a type or an effect that could not be found.

use asterion_diag::ErrorReported;

use crate::signature::{Signature, SignatureKind};
use crate::types::TypeRef;

impl Signature {
    /// A mistake in its types or effects, which was reported.
    #[must_use]
    pub fn error(&self) -> Option<ErrorReported> {
        let mut types = self.types.iter();
        let in_types = types.find_map(|(_, ty)| match &ty.content {
            TypeRef::Error(error) => Some(*error),
            TypeRef::Function(function) => function.effects.error,
            TypeRef::Row(row) => row.error,
            _ => None,
        });
        in_types.or(match &self.kind {
            SignatureKind::Function(function) => function.effects.error,
            _ => None,
        })
    }
}
