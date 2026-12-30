//! What others ask about a signature: which types and effects it is about.

use asterion_span::{ItemId, UnorderedSet};

use super::{Signature, SignatureKind, TypeDefinition};
use crate::modules::item_tree::{Item, ItemKind};
use crate::modules::names::BuiltIn;
use crate::modules::of_types::Owner;
use crate::types::{Row, TypeId, TypeRef};

/// Finds the signature of a declaration, which says what the name of an alias stands for (TYP-13).
pub type Signatures<'program> = dyn Fn(ItemId) -> Option<&'program Signature> + 'program;

/// How often the name of an alias is followed. More than this is a circle, which is reported.
const STEPS: usize = 64;

/// What a type in a signature is, without what is in its brackets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    /// A type that has a module.
    Of(Owner),
    /// A type parameter, or what an implementation chooses. A type with a mistake counts as one, because
    /// nothing should follow from the mistake.
    Any,
    /// A tuple, a function, or effects.
    Other,
}

impl Signature {
    /// Whether a type stands anywhere in the signature.
    #[must_use]
    pub fn names(&self, item: ItemId) -> bool {
        self.types
            .iter()
            .any(|(_, ty)| matches!(ty.content, TypeRef::Named(named, _) if named == item))
    }

    /// What a type of the signature is.
    #[must_use]
    pub fn head(&self, ty: TypeId, all: &Signatures<'_>) -> Head {
        let (mut signature, mut ty) = (self, ty);
        for _ in 0..STEPS {
            match &signature.types[ty].content {
                TypeRef::WithModes(_, inner) | TypeRef::Own(inner) => ty = *inner,
                TypeRef::Named(item, _) => {
                    let Some((of_alias, target)) = alias(*item, all) else {
                        return Head::Of(Owner::Named(*item));
                    };
                    (signature, ty) = (of_alias, target);
                }
                TypeRef::Primitive(primitive) => {
                    return Head::Of(Owner::BuiltIn(BuiltIn::Primitive(*primitive)));
                }
                TypeRef::Array(_) => return Head::Of(Owner::BuiltIn(BuiltIn::Array)),
                TypeRef::Param(_)
                | TypeRef::Associated(..)
                | TypeRef::Chosen(..)
                | TypeRef::Error(_) => return Head::Any,
                TypeRef::Tuple(_) | TypeRef::Function(_) | TypeRef::Row(_) => return Head::Other,
            }
        }
        Head::Any
    }

    /// Whether this is a function whose first parameter is for a value of the type, or of any type
    /// (EXP-64). A type without a module, such as a tuple, is `None`.
    #[must_use]
    pub fn takes(&self, owner: Option<Owner>, all: &Signatures<'_>) -> bool {
        self.first(all).is_some_and(|head| {
            head == Head::Any || owner.is_some_and(|owner| head == Head::Of(owner))
        })
    }

    /// What the first parameter of a function is.
    #[must_use]
    pub fn first(&self, all: &Signatures<'_>) -> Option<Head> {
        let SignatureKind::Function(function) = &self.kind else {
            return None;
        };
        Some(self.head(function.parameters.first()?.ty, all))
    }

    /// Whether this is a function that takes or gives a value of the type, also inside of another type, as
    /// `parse(text: String) -> Option[Day]` does for `Day` (EXP-40).
    #[must_use]
    pub fn takes_or_gives(&self, owner: Owner, all: &Signatures<'_>) -> bool {
        let SignatureKind::Function(function) = &self.kind else {
            return false;
        };
        let types = function.parameters.iter().map(|parameter| parameter.ty);
        self.has_type(types.collect(), owner, all) || self.gives(owner, all)
    }

    /// Whether this is a function that gives a value of the type, also inside of another type.
    #[must_use]
    pub fn gives(&self, owner: Owner, all: &Signatures<'_>) -> bool {
        let SignatureKind::Function(function) = &self.kind else {
            return false;
        };
        self.has_type(vec![function.result], owner, all)
    }

    fn has_type(&self, types: Vec<TypeId>, owner: Owner, all: &Signatures<'_>) -> bool {
        let mut parts = self.parts(types, all).into_iter();
        parts.any(|(signature, ty)| {
            matches!(signature.types[ty].content, TypeRef::Error(_))
                || signature.head(ty, all) == Head::Of(owner)
        })
    }

    /// Whether this is a function with the effect, or one that gives something with it, as the `Stream` of
    /// `Files.lines` has `Files` (EXP-40, EXP-62).
    #[must_use]
    pub fn has_effect(&self, effect: ItemId, all: &Signatures<'_>) -> bool {
        let SignatureKind::Function(function) = &self.kind else {
            return false;
        };
        let has = |row: &Row| row.effects.iter().any(|used| used.effect == effect);
        let row = &function.effects;
        let mut given = self.parts(vec![function.result], all).into_iter();
        row.error.is_some()
            || has(row)
            || given.any(|(signature, ty)| match &signature.types[ty].content {
                TypeRef::Row(row) => has(row),
                TypeRef::Function(function) => has(&function.effects),
                TypeRef::Named(..)
                | TypeRef::Tuple(_)
                | TypeRef::Array(_)
                | TypeRef::WithModes(..)
                | TypeRef::Own(_)
                | TypeRef::Chosen(..)
                | TypeRef::Primitive(_)
                | TypeRef::Param(_)
                | TypeRef::Associated(..)
                | TypeRef::Error(_) => false,
            })
    }

    /// The types and all of their parts, each with the signature that it is written in.
    fn parts<'parts>(
        &'parts self,
        types: Vec<TypeId>,
        all: &'parts Signatures<'_>,
    ) -> Vec<(&'parts Self, TypeId)> {
        let mut left: Vec<(&Self, TypeId)> = types.into_iter().map(|ty| (self, ty)).collect();
        let mut found = Vec::new();
        let mut seen = UnorderedSet::default();
        while let Some((signature, ty)) = left.pop() {
            found.push((signature, ty));
            let parts: Vec<TypeId> = match &signature.types[ty].content {
                TypeRef::Named(item, arguments) => {
                    if let Some(target) = alias(*item, all).filter(|_| seen.insert(*item)) {
                        left.push(target);
                    }
                    arguments.to_vec()
                }
                TypeRef::Tuple(parts) => parts.to_vec(),
                TypeRef::Array(inner)
                | TypeRef::WithModes(_, inner)
                | TypeRef::Own(inner)
                | TypeRef::Chosen(inner, ..) => vec![*inner],
                TypeRef::Function(function) => {
                    let parameters = function.parameters.iter().copied();
                    parameters.chain([function.result]).collect()
                }
                TypeRef::Primitive(_)
                | TypeRef::Param(_)
                | TypeRef::Associated(..)
                | TypeRef::Error(_)
                | TypeRef::Row(_) => Vec::new(),
            };
            left.extend(parts.into_iter().map(|part| (signature, part)));
        }
        found
    }
}

/// The type that the name `item` stands for, if it is an alias.
fn alias<'program>(
    item: ItemId,
    all: &Signatures<'program>,
) -> Option<(&'program Signature, TypeId)> {
    let signature = all(item)?;
    if let SignatureKind::Type(TypeDefinition::Alias(target), _) = &signature.kind {
        return Some((signature, *target));
    }
    None
}

/// The type that a declaration stands for, after the names of aliases. `None` if it is one without a
/// module.
#[must_use]
pub fn owner_of(item: &Item, all: &Signatures<'_>) -> Option<Owner> {
    if let ItemKind::BuiltIn(built_in) = item.kind {
        return built_in.map(Owner::BuiltIn);
    }
    let Some((signature, target)) = alias(item.id, all) else {
        return Some(Owner::Named(item.id));
    };
    match signature.head(target, all) {
        Head::Of(owner) => Some(owner),
        Head::Any | Head::Other => None,
    }
}
