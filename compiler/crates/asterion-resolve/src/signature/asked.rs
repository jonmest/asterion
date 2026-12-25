//! What others ask about a signature.

use asterion_span::ItemId;

use super::Signature;
use crate::types::{TypeId, TypeRef};

impl Signature {
    /// Whether a type stands anywhere in the signature.
    #[must_use]
    pub fn names(&self, item: ItemId) -> bool {
        self.named().any(|named| named == item)
    }

    /// The types that stand anywhere in the signature.
    pub fn named(&self) -> impl Iterator<Item = ItemId> {
        self.types.iter().filter_map(|(_, ty)| {
            if let TypeRef::Named(named, _) = ty.content {
                Some(named)
            } else {
                None
            }
        })
    }

    /// The effects that a type argument in the signature names, as in `Stream[String, Files]`.
    pub fn effects_of_types(&self) -> impl Iterator<Item = ItemId> {
        let rows = self.types.iter().filter_map(|(_, ty)| {
            if let TypeRef::Row(row) = &ty.content {
                Some(row.effects.iter())
            } else {
                None
            }
        });
        rows.flatten().map(|used| used.effect)
    }

    /// The traits that a type parameter has as bounds. There are none for any other type.
    pub fn bounds_of(&self, mut ty: TypeId) -> impl Iterator<Item = ItemId> {
        while let TypeRef::WithModes(_, inner) = self.types[ty].content {
            ty = inner;
        }
        let generic = if let TypeRef::Param(parameter) = self.types[ty].content {
            self.generics.get(parameter.position())
        } else {
            None
        };
        let bounds = generic.into_iter().flat_map(|generic| &generic.bounds);
        bounds.filter_map(|bound| bound.of.ok())
    }
}
