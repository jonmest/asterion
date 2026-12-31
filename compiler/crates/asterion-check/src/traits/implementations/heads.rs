//! Which implementations can be the ones for a type, by the outermost part of both types: that for
//! `Order` is not the one for `Item` or `Array[Item]`. A trait such as `Debug` has an implementation for
//! nearly every type of a program, so a type is only compared with the few that have its outermost
//! part, and not with all of them.

use asterion_resolve::{Primitive, Signature, SignatureKind, TypeDefinition, TypeId, TypeRef};
use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::types::ty::Ty;

/// The outermost part of a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Head {
    Primitive(Primitive),
    Array,
    Named(ItemId),
    Tuple(usize),
}

/// An implementation, and its position among those of its trait.
#[derive(Debug, Clone, Copy)]
pub(super) struct Placed {
    pub(super) position: usize,
    pub(super) item: ItemId,
}

/// The implementations of each trait by the outermost part of the type that they are for.
#[derive(Debug, Default)]
pub(super) struct ByHead {
    known: UnorderedMap<(ItemId, Head), Vec<Placed>>,
    /// Those of each trait that can be for a type with any outermost part, as one for a type
    /// parameter or for an alias.
    others: UnorderedMap<ItemId, Vec<Placed>>,
    /// The types that are no aliases.
    types: UnorderedSet<ItemId>,
}

impl ByHead {
    /// Remembers a declaration if it is a type that is no alias.
    pub(super) fn add_type(&mut self, item: ItemId, signature: &Signature) {
        if let SignatureKind::Type(definition, _) = &signature.kind
            && !matches!(definition, TypeDefinition::Alias(_))
        {
            self.types.insert(item);
        }
    }

    /// Adds the implementation of a trait at a position among all of that trait. All types have to
    /// be there already.
    pub(super) fn add(
        &mut self,
        of: ItemId,
        placed: Placed,
        target: TypeId,
        signature: &Signature,
    ) {
        let head = self.written(&signature.types[target].content);
        let list = match head {
            Some(head) => self.known.or_default((of, head)),
            None => self.others.or_default(of),
        };
        list.push(placed);
    }

    /// The outermost part of a type as it is written, if it says what that of the type is.
    fn written(&self, target: &TypeRef) -> Option<Head> {
        match target {
            TypeRef::Primitive(primitive) => Some(Head::Primitive(*primitive)),
            TypeRef::Array(_) => Some(Head::Array),
            TypeRef::Tuple(parts) => Some(Head::Tuple(parts.len())),
            TypeRef::Named(item, _) => self.types.contains(item).then_some(Head::Named(*item)),
            TypeRef::Error(_)
            | TypeRef::Param(_)
            | TypeRef::Associated(..)
            | TypeRef::Own(_)
            | TypeRef::Chosen(..)
            | TypeRef::Function(_)
            | TypeRef::WithModes(..)
            | TypeRef::Row(_) => None,
        }
    }

    /// The implementations of a trait that can be for `ty`, in the order of the program. `None` if
    /// its outermost part is not known, or if it is one that no implementation is listed by.
    pub(super) fn of(&self, of: ItemId, ty: &Ty) -> Option<Vec<ItemId>> {
        let head = match ty {
            Ty::Primitive(primitive) => Head::Primitive(*primitive),
            Ty::Array(_) => Head::Array,
            Ty::Named(item, _) => Head::Named(*item),
            Ty::Tuple(parts) => Head::Tuple(parts.len()),
            Ty::Error(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => return None,
        };
        let known = self.known.get(&(of, head)).into_iter().flatten();
        let others = self.others.get(&of).into_iter().flatten();
        let mut all: Vec<Placed> = known.chain(others).copied().collect();
        all.sort_unstable_by_key(|placed| placed.position);
        Some(all.into_iter().map(|placed| placed.item).collect())
    }
}
