//! Finds the way from a type to a type inside it, for a message about `deriving (Remote)`
//! (PRG-20).

use asterion_resolve::{Payload, Signature, TypeDefinition, TypeId};
use asterion_span::ItemId;

use crate::context::Context;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Unifier;
use crate::types::written::{Source, Written};

/// The path of names from `from` to `to`, or `None` if `to` is not inside `from`.
pub(super) fn path(
    context: Context<'_>,
    unifier: &mut Unifier,
    item: ItemId,
    from: TyId,
    to: TyId,
) -> Option<Vec<String>> {
    let mut path = Path {
        context,
        unifier,
        item,
        seen: Vec::new(),
    };
    path.at(from, to)
}

struct Path<'state, 'program> {
    context: Context<'program>,
    unifier: &'state mut Unifier,
    /// The declaration whose types are being converted, for hidden diagnostics.
    item: ItemId,
    /// The types being visited, so that a type that contains itself ends.
    seen: Vec<TyId>,
}

impl Path<'_, '_> {
    fn at(&mut self, from: TyId, to: TyId) -> Option<Vec<String>> {
        if from == to {
            return Some(Vec::new());
        }
        if self.seen.contains(&from) {
            return None;
        }
        self.seen.push(from);
        let found = self.step(from, to);
        self.seen.pop();
        found
    }

    fn step(&mut self, from: TyId, to: TyId) -> Option<Vec<String>> {
        let ty = self.unifier.get(from).clone();
        match ty {
            Ty::Array(element) => {
                let inner = self.at(element, to)?;
                Some(with_prefix(inner, "element".to_owned()))
            }
            Ty::Named(item, arguments) => self.named(item, &arguments, to),
            Ty::Tuple(parts) => {
                for (position, part) in parts.iter().enumerate() {
                    if let Some(inner) = self.at(*part, to) {
                        let prefix = format!("element {}", position + 1);
                        return Some(with_prefix(inner, prefix));
                    }
                }
                None
            }
            Ty::Error(_)
            | Ty::Primitive(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => None,
        }
    }

    fn named(&mut self, item: ItemId, arguments: &[TyId], to: TyId) -> Option<Vec<String>> {
        let declared = self.context.declared(item)?;
        let (signature, definition) = (declared.signature, declared.definition);
        match definition {
            TypeDefinition::Record(fields) => {
                for field in fields {
                    let label = format!("field `{}`", self.context.text(field.name));
                    let ty = self.convert(signature, arguments, field.ty);
                    if let Some(inner) = self.at(ty, to) {
                        return Some(with_prefix(inner, label));
                    }
                }
            }
            TypeDefinition::Sum(variants) => {
                for variant in variants {
                    let label = format!("variant `{}`", self.context.text(variant.name));
                    let found = self.payload(signature, arguments, &variant.payload, to);
                    if let Some(inner) = found {
                        return Some(with_prefix(inner, label));
                    }
                }
            }
            TypeDefinition::Alias(target) | TypeDefinition::Wrapper(target) => {
                let ty = self.convert(signature, arguments, *target);
                if let Some(inner) = self.at(ty, to) {
                    return Some(inner);
                }
            }
        }
        for (position, argument) in arguments.iter().enumerate() {
            if let Some(inner) = self.at(*argument, to) {
                let prefix = format!("type argument {}", position + 1);
                return Some(with_prefix(inner, prefix));
            }
        }
        None
    }

    fn payload(
        &mut self,
        signature: &Signature,
        arguments: &[TyId],
        payload: &Payload,
        to: TyId,
    ) -> Option<Vec<String>> {
        match payload {
            Payload::Nothing => None,
            Payload::Positional(parts) => {
                for (position, part) in parts.iter().enumerate() {
                    let ty = self.convert(signature, arguments, *part);
                    if let Some(inner) = self.at(ty, to) {
                        let prefix = format!("value {}", position + 1);
                        return Some(with_prefix(inner, prefix));
                    }
                }
                None
            }
            Payload::Labeled(fields) => {
                for field in fields {
                    let label = format!("field `{}`", self.context.text(field.name));
                    let ty = self.convert(signature, arguments, field.ty);
                    if let Some(inner) = self.at(ty, to) {
                        return Some(with_prefix(inner, label));
                    }
                }
                None
            }
        }
    }

    fn convert(&mut self, signature: &Signature, arguments: &[TyId], ty: TypeId) -> TyId {
        let source = Source::new(signature, arguments);
        let types = &mut self.unifier.types;
        Written::silent(self.context, self.item, types, |written| {
            written.ty(ty, source)
        })
    }
}

/// Puts `prefix` before the steps of a path.
fn with_prefix(mut inner: Vec<String>, prefix: String) -> Vec<String> {
    inner.insert(0, prefix);
    inner
}
