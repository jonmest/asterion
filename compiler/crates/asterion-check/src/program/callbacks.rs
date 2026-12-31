//! The effects of functions that cross to foreign code (FFI-22, FFI-27).

use asterion_span::ItemId;

use crate::program::shapes::{NoShape, Shapes};
use crate::types::ty::{Ty, TyId};

impl Shapes<'_, '_> {
    /// A function that foreign code calls can have the effects of the function from foreign code
    /// that gets it, except `Async` (FFI-27). Effects with a mistake were reported.
    pub(super) fn problem_of_effects(&mut self, row: TyId) -> Option<NoShape> {
        let (Some(effects), Some(allowed)) = (self.effects(row), self.effects(self.allowed)) else {
            return Some(NoShape::Broken);
        };
        let items: Vec<ItemId> = effects.iter().filter_map(|ty| self.effect(*ty)).collect();
        let waits = self.context.async_effect();
        if waits.is_some_and(|waits| items.contains(&waits)) {
            return Some(NoShape::Waits);
        }
        if !effects.iter().all(|effect| allowed.contains(effect)) {
            return Some(NoShape::NotInRow);
        }
        for item in items {
            if !self.context.is_io(item) && !self.passed.contains(&item) {
                self.passed.push(item);
            }
        }
        None
    }

    /// The effects in a row. `None` if it has a mistake.
    fn effects(&self, row: TyId) -> Option<Box<[TyId]>> {
        match self.types.get(row) {
            Ty::Row(row) => Some(row.effects.clone()),
            Ty::Error(_)
            | Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => None,
        }
    }

    /// The declaration of an effect in a row. `None` for a type parameter that stands for effects.
    fn effect(&self, ty: TyId) -> Option<ItemId> {
        match self.types.get(ty) {
            Ty::Effect(item, _) => Some(*item),
            Ty::Error(_)
            | Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Shared(_)
            | Ty::Variable(_) => None,
        }
    }

    /// A function from foreign code can have only `IO`, as a foreign function (FFI-22).
    pub(super) fn problem_of_foreign_effects(&self, row: TyId) -> Option<NoShape> {
        let effects = match self.types.get(row) {
            Ty::Row(row) if row.rest.is_none() => &row.effects,
            Ty::Error(_) => return Some(NoShape::Broken),
            Ty::Row(_)
            | Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => return Some(NoShape::ForeignEffects),
        };
        let mut effects = effects.iter().map(|effect| self.types.get(*effect));
        let is_io =
            |effect: &Ty| matches!(effect, Ty::Effect(item, _) if self.context.is_io(*item));
        (!effects.all(is_io)).then_some(NoShape::ForeignEffects)
    }
}
