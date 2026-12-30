//! Types as the checker sees them: complete, with aliases replaced by what they stand for.

use asterion_diag::ErrorReported;
use asterion_resolve::{LocalId, ParamId, Primitive};
use asterion_span::{Arena, ArenaIndex, ItemId, Symbol, UnorderedMap, UnorderedSet};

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
    /// `Array[T]`, by the type of its elements.
    Array(TyId),
    /// A record, sum type, or `opaque` type, and its type arguments.
    Named(ItemId, Box<[TyId]>),
    /// A type parameter of the declaration that is checked.
    Param(ParamId),
    /// `I.Item`, where nobody knows yet which implementation decides it (TYP-34).
    Associated(Associated),
    /// `(A, B)`
    Tuple(Box<[TyId]>),
    /// `fn(A) -> B does E`
    Function(Function),
    /// What code can do besides having a result, as in `Fail[X], E` (EFF-07).
    Row(Row),
    /// `Fail[X]`. Only in a row.
    Effect(ItemId, Box<[TyId]>),
    /// The effect `Mutate` of a closure that shares this variable with code around it, which ends
    /// where the variable ends (EFF-59). Only in a row and while code is checked; never in
    /// [`Checked`](crate::Checked).
    Shared(LocalId),
    /// A type that is still to be found out. Only while code is checked; never in
    /// [`Checked`](crate::Checked).
    Variable(VariableId),
}

/// A type that the implementation of a trait chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Associated {
    /// The type that implements the trait.
    pub of: TyId,
    /// The trait.
    pub by: ItemId,
    /// The name after the dot.
    pub name: Symbol,
}

/// The type of a function.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Function {
    /// The types of its parameters.
    pub parameters: Box<[TyId]>,
    /// For each parameter, whether it is `local`: the function does not keep the argument
    /// (MODE-41).
    pub local: Box<[bool]>,
    /// The type of its result.
    pub result: TyId,
    /// Its effects.
    pub row: TyId,
}

/// Effects.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Row {
    /// The effects, and the type parameters that stand for others.
    pub effects: Box<[TyId]>,
    /// A variable for more effects. Only while code is checked.
    pub rest: Option<TyId>,
}

/// Storage for types.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Types {
    all: Arena<Ty>,
    known: UnorderedMap<Ty, TyId>,
    /// How large each type is, in the same order.
    sizes: Vec<Size>,
}

/// How large a type is, without looking into variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Size {
    /// How many types are inside of each other.
    depth: usize,
    /// How many types it consists of when it is written out.
    count: usize,
}

impl Types {
    /// Stores a type, unless it is already there.
    pub fn add(&mut self, ty: Ty) -> TyId {
        if let Some(known) = self.known.get(&ty) {
            return *known;
        }
        let inside = ty.parts().map(|part| self.depth(part)).max();
        let parts = ty.parts().map(|part| self.size(part));
        self.sizes.push(Size {
            depth: inside.unwrap_or(0) + 1,
            count: parts.fold(1_usize, usize::saturating_add),
        });
        let id = self.all.alloc(ty.clone());
        self.known.insert(ty, id);
        id
    }

    /// Looks up a type.
    #[must_use]
    pub fn get(&self, id: TyId) -> &Ty {
        &self.all[id]
    }

    /// Whether both are functions, and the second one has other effects although the effects of the
    /// first one contain a type parameter.
    pub(crate) fn is_widened(&self, found: TyId, wanted: TyId) -> bool {
        let (Ty::Function(found), Ty::Function(wanted)) = (self.get(found), self.get(wanted))
        else {
            return false;
        };
        let mut effects = self.get(found.row).parts();
        found.row != wanted.row && effects.any(|effect| matches!(self.get(effect), Ty::Param(_)))
    }

    /// Whether any part of a type is not known because of an error.
    pub(crate) fn has_error(&self, ty: TyId) -> bool {
        let parts = self.all_parts(ty);
        parts.iter().any(|ty| matches!(self.get(*ty), Ty::Error(_)))
    }

    /// A type and everything inside of it, each of them once.
    pub(crate) fn all_parts(&self, ty: TyId) -> Vec<TyId> {
        let mut seen = UnorderedSet::default();
        let mut found = Vec::new();
        let mut left = vec![ty];
        while let Some(ty) = left.pop() {
            if seen.insert(ty) {
                found.push(ty);
                left.extend(self.get(ty).parts());
            }
        }
        found
    }

    pub(crate) fn depth(&self, id: TyId) -> usize {
        self.sizes.get(id.position()).map_or(0, |size| size.depth)
    }

    pub(crate) fn size(&self, id: TyId) -> usize {
        self.sizes.get(id.position()).map_or(1, |size| size.count)
    }

    pub(crate) fn primitive(&mut self, primitive: Primitive) -> TyId {
        self.add(Ty::Primitive(primitive))
    }

    /// No effects.
    pub(crate) fn pure(&mut self) -> TyId {
        self.add(Ty::Row(Row::default()))
    }

    pub(crate) fn error(&mut self, error: ErrorReported) -> TyId {
        self.add(Ty::Error(error))
    }
}

impl Ty {
    /// The types that this one consists of.
    pub fn parts(&self) -> impl Iterator<Item = TyId> {
        let (parts, others) = match self {
            Self::Named(_, parts) | Self::Tuple(parts) | Self::Effect(_, parts) => {
                (&parts[..], [None, None])
            }
            Self::Function(function) => {
                let others = [Some(function.result), Some(function.row)];
                (&function.parameters[..], others)
            }
            Self::Array(part) | Self::Associated(Associated { of: part, .. }) => {
                (&[][..], [Some(*part), None])
            }
            Self::Row(row) => (&row.effects[..], [row.rest, None]),
            Self::Error(_)
            | Self::Primitive(_)
            | Self::Param(_)
            | Self::Variable(_)
            | Self::Shared(_) => (&[][..], [None, None]),
        };
        parts.iter().copied().chain(others.into_iter().flatten())
    }

    /// The same type with other parts. Calls `change` for each part, in order.
    pub(crate) fn with_parts<E>(
        &self,
        mut change: impl FnMut(TyId) -> Result<TyId, E>,
    ) -> Result<Self, E> {
        let mut all = |parts: &[TyId]| -> Result<Box<[TyId]>, E> {
            parts.iter().map(|part| change(*part)).collect()
        };
        Ok(match self {
            Self::Named(item, parts) => Self::Named(*item, all(parts)?),
            Self::Array(element) => Self::Array(change(*element)?),
            Self::Associated(associated) => Self::Associated(Associated {
                of: change(associated.of)?,
                ..*associated
            }),
            Self::Tuple(parts) => Self::Tuple(all(parts)?),
            Self::Effect(item, parts) => Self::Effect(*item, all(parts)?),
            Self::Function(function) => Self::Function(Function {
                parameters: all(&function.parameters)?,
                local: function.local.clone(),
                result: change(function.result)?,
                row: change(function.row)?,
            }),
            Self::Row(row) => Self::Row(Row {
                effects: all(&row.effects)?,
                rest: row.rest.map(change).transpose()?,
            }),
            Self::Error(_)
            | Self::Primitive(_)
            | Self::Param(_)
            | Self::Variable(_)
            | Self::Shared(_) => self.clone(),
        })
    }
}
