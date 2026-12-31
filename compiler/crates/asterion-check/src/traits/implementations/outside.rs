//! Types that have no form outside of the program, although what is in them has one: an `Option` of
//! something that can be `null` itself, and a `Map` whose keys are no text and no number (TYP-26).

use asterion_resolve::{Payload, Primitive, Signature, SignatureKind, TypeDefinition, TypeId};
use asterion_span::ItemId;
use asterion_spec::library::names;

use crate::checker::Checker;
use crate::context::Context;
use crate::traits::search::Search;
use crate::types::ty::{Ty, TyId};
use crate::types::written::{Source, Written};

/// How deep types are followed that wrap each other.
const DEPTH: usize = 16;

const HOW_TO_AVOID_TWO_NULLS: &str = "an `Option` in an `Option` cannot be written, because `None` \
                                      and `Some(None)` would both be `null`; use `Value`, which \
                                      has `Null`, or write a type of your own with a variant for \
                                      each case";

const HOW_TO_KEEP_OTHER_KEYS: &str = "a map becomes an object in JSON, so its keys can be only \
                                      texts, numbers, or variants without fields; for other keys, \
                                      write an `Array` of records with the key and the value";

/// What a derived implementation makes of a type.
enum Form<'program> {
    /// Another type, which this one is around.
    Around(TypeId, &'program Signature),
    /// The name of a variant.
    Name,
    /// Anything else that `deriving` writes.
    Object,
    /// Nobody knows, because the implementation is written by hand.
    ByHand,
}

impl Context<'_> {
    /// Whether the trait is about the form of a value outside.
    fn is_about_the_outside(&self, of: ItemId) -> bool {
        let traits = [names::ENCODE, names::DECODE, names::SHAPED];
        traits.into_iter().any(|known| self.is(of, known))
    }
}

/// Whether a type is one of the two kinds of maps.
fn is_map(context: &Context<'_>, item: ItemId) -> bool {
    context.is(item, names::MAP) || context.is(item, names::SORTED_MAP)
}

impl<'program> Search<'program, '_> {
    /// Whether the type cannot implement the trait because it would have no form outside.
    pub(crate) fn has_no_form(&mut self, ty: TyId, of: ItemId) -> bool {
        let Ty::Named(item, arguments) = self.unifier.get(ty).clone() else {
            return false;
        };
        if self.context.option() == Some(item)
            && let [inside] = arguments[..]
        {
            return self.context.is_about_the_outside(of) && self.can_be_null(inside, 0);
        }
        if let [key, _] = arguments[..]
            && is_map(&self.context, item)
        {
            return self.context.is_about_the_outside(of) && !self.can_be_a_name(key, 0);
        }
        false
    }

    /// Whether `null` is a value of the type outside.
    fn can_be_null(&mut self, ty: TyId, depth: usize) -> bool {
        let ty = self.unifier.resolve(ty);
        let (item, arguments) = match self.unifier.get(ty).clone() {
            Ty::Named(item, arguments) => (item, arguments),
            Ty::Primitive(primitive) => return primitive == Primitive::Unit,
            Ty::Error(_)
            | Ty::Array(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => return false,
        };
        if self.context.option() == Some(item) || self.context.is(item, names::VALUE) {
            return true;
        }
        if self.context.is(item, names::SECRET)
            && let [inside] = arguments[..]
        {
            return depth < DEPTH && self.can_be_null(inside, depth + 1);
        }
        match self.form(item) {
            Form::Around(inside, signature) if depth < DEPTH => {
                let inside = self.inside(item, inside, signature, &arguments);
                self.can_be_null(inside, depth + 1)
            }
            Form::Around(..) | Form::Name | Form::Object | Form::ByHand => false,
        }
    }

    /// Whether a value of the type can be the name of a field outside.
    fn can_be_a_name(&mut self, ty: TyId, depth: usize) -> bool {
        let ty = self.unifier.resolve(ty);
        let (item, arguments) = match self.unifier.get(ty).clone() {
            Ty::Named(item, arguments) => (item, arguments),
            Ty::Array(_) | Ty::Tuple(_) | Ty::Function(_) => return false,
            // What stands for a type is known where the code is used.
            Ty::Error(_)
            | Ty::Primitive(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => return true,
        };
        let others = [
            names::VALUE,
            names::LIST,
            names::SET,
            names::SORTED_SET,
            names::MAP,
            names::SORTED_MAP,
        ];
        if self.context.option() == Some(item)
            || others.into_iter().any(|known| self.context.is(item, known))
        {
            return false;
        }
        match self.form(item) {
            Form::Around(inside, signature) if depth < DEPTH => {
                let inside = self.inside(item, inside, signature, &arguments);
                self.can_be_a_name(inside, depth + 1)
            }
            Form::Around(..) | Form::Object => false,
            Form::Name | Form::ByHand => true,
        }
    }

    /// The type that another one is around.
    fn inside(
        &mut self,
        item: ItemId,
        inside: TypeId,
        signature: &Signature,
        arguments: &[TyId],
    ) -> TyId {
        let source = Source::new(signature, arguments);
        Written::silent(self.context, item, &mut self.unifier.types, |written| {
            written.ty(inside, source)
        })
    }

    fn form(&self, item: ItemId) -> Form<'program> {
        let Some(signature) = (self.context.signatures)(item) else {
            return Form::ByHand;
        };
        let SignatureKind::Type(definition, derived) = &signature.kind else {
            return Form::ByHand;
        };
        let is_it =
            |of: ItemId| self.context.is(of, names::ENCODE) || self.context.is(of, names::DECODE);
        let Some(derived) = derived.iter().find(|one| one.of.is_ok_and(is_it)) else {
            return Form::ByHand;
        };
        match definition {
            TypeDefinition::Alias(inside) | TypeDefinition::Wrapper(inside) => {
                Form::Around(*inside, signature)
            }
            TypeDefinition::Sum(variants) => {
                let holds_nothing = |payload: &Payload| !matches!(payload, Payload::Labeled(fields) if !fields.is_empty());
                let is_name = derived.outside.tag.is_none()
                    && variants
                        .iter()
                        .all(|variant| holds_nothing(&variant.payload));
                if is_name { Form::Name } else { Form::Object }
            }
            TypeDefinition::Record(_) => Form::Object,
        }
    }
}

impl Checker<'_, '_> {
    /// What to write in place of a type that has no form outside, if that is why it does not implement the
    /// trait `of`. Every other type of this kind lacks the trait because of what is in it.
    pub(crate) fn instead_of_no_form(&self, ty: TyId, of: ItemId) -> Option<&'static str> {
        let Ty::Named(item, _) = *self.unifier.get(ty) else {
            return None;
        };
        if !self.context.is_about_the_outside(of) {
            None
        } else if self.context.option() == Some(item) {
            Some(HOW_TO_AVOID_TWO_NULLS)
        } else if is_map(&self.context, item) {
            Some(HOW_TO_KEEP_OTHER_KEYS)
        } else {
            None
        }
    }
}
