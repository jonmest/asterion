//! Types as the checker sees them: complete, with aliases replaced by what they stand for.

use asterion_diag::ErrorReported;
use asterion_resolve::{ParamId, Primitive};
use asterion_span::{Arena, ArenaIndex, ItemId, UnorderedMap};

use crate::types::unify::VariableId;

/// A type in [`Types`]. Two equal types always have the same index.
pub type TyId = ArenaIndex<Ty>;

/// A type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ty {
    /// A type that is not known because of an error, which was reported. It fits everywhere.
    Error(ErrorReported),
    /// A type that is built into the language.
    Primitive(Primitive),
    /// A record, sum type, or `opaque` type, and its type arguments.
    Named(ItemId, Box<[TyId]>),
    /// A type parameter of the declaration that is checked.
    Param(ParamId),
    /// `(A, B)`
    Tuple(Box<[TyId]>),
    /// `fn(A) -> B`
    Function(Box<[TyId]>, TyId),
    /// A type that is still to be found out. Only while code is checked; never in
    /// [`Checked`](crate::Checked).
    Variable(VariableId),
}

/// Storage for types.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Types {
    all: Arena<Ty>,
    known: UnorderedMap<Ty, TyId>,
    /// How many types are inside of each other in each type, without looking into variables.
    depths: UnorderedMap<TyId, usize>,
}

impl Types {
    /// Stores a type, unless it is already there.
    pub fn add(&mut self, ty: Ty) -> TyId {
        if let Some(known) = self.known.get(&ty) {
            return *known;
        }
        let inside = ty.parts().map(|part| self.depth(part)).max();
        let id = self.all.alloc(ty.clone());
        self.depths.insert(id, inside.unwrap_or(0) + 1);
        self.known.insert(ty, id);
        id
    }

    /// Looks up a type.
    #[must_use]
    pub fn get(&self, id: TyId) -> &Ty {
        &self.all[id]
    }

    pub(crate) fn depth(&self, id: TyId) -> usize {
        self.depths.get(&id).copied().unwrap_or(0)
    }

    pub(crate) fn primitive(&mut self, primitive: Primitive) -> TyId {
        self.add(Ty::Primitive(primitive))
    }

    pub(crate) fn error(&mut self, error: ErrorReported) -> TyId {
        self.add(Ty::Error(error))
    }
}

impl Ty {
    /// The types that this one consists of.
    pub fn parts(&self) -> impl Iterator<Item = TyId> {
        let (parts, last) = match self {
            Self::Named(_, parts) | Self::Tuple(parts) => (&parts[..], None),
            Self::Function(parameters, result) => (&parameters[..], Some(*result)),
            Self::Error(_) | Self::Primitive(_) | Self::Param(_) | Self::Variable(_) => {
                (&[][..], None)
            }
        };
        parts.iter().copied().chain(last)
    }

    /// The same type with other parts. Calls `change` for each part, in order.
    pub(crate) fn with_parts<E>(
        &self,
        mut change: impl FnMut(TyId) -> Result<TyId, E>,
    ) -> Result<Self, E> {
        Ok(match self {
            Self::Named(item, parts) => {
                let parts: Result<_, E> = parts.iter().map(|part| change(*part)).collect();
                Self::Named(*item, parts?)
            }
            Self::Tuple(parts) => {
                let parts: Result<_, E> = parts.iter().map(|part| change(*part)).collect();
                Self::Tuple(parts?)
            }
            Self::Function(parameters, result) => {
                let changed: Result<_, E> = parameters.iter().map(|part| change(*part)).collect();
                Self::Function(changed?, change(*result)?)
            }
            Self::Error(_) | Self::Primitive(_) | Self::Param(_) | Self::Variable(_) => {
                self.clone()
            }
        })
    }
}
