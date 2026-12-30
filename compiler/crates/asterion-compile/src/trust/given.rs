//! The system effects that a declaration gives to whoever uses it (PKG-11).
//!
//! `fn load() -> String does Files` gives `Files`, and so does `fn loader() -> fn() -> String does
//! Files`, whose code runs when the caller calls the result. `fn fake(body: fn() -> i32 does Files) ->
//! i32` does not: the function with this effect comes from the caller, and `fake` cannot call it
//! without a handler of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_check::Context;
use asterion_resolve::{
    Abstraction, Binding, FunctionSignature, Generic, Implementation, ItemKind, Operation, ParamId,
    Payload, Row, Signature, SignatureKind, TypeDefinition, TypeId, TypeRef,
};
use asterion_span::{ItemId, UnorderedMap};

use crate::project::Project;
use crate::surface::shapes;

/// Which side of a signature a type is on: whether the declaration gives values of this type to
/// others, or gets them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Sides {
    #[default]
    Neither,
    Given,
    Taken,
    Both,
}

impl Sides {
    /// The sides of a type that is on the side `inside` of a type on these sides: what a function
    /// takes that others give is given to it.
    fn of(self, inside: Self) -> Self {
        match (self, inside) {
            (Self::Neither, _) | (_, Self::Neither) => Self::Neither,
            (Self::Both, _) | (_, Self::Both) => Self::Both,
            (Self::Given, side) | (side, Self::Given) => side,
            (Self::Taken, Self::Taken) => Self::Given,
        }
    }

    fn add(&mut self, other: Self) {
        *self = match (*self, other) {
            (Self::Neither, side) | (side, Self::Neither) => side,
            (Self::Given, Self::Given) => Self::Given,
            (Self::Taken, Self::Taken) => Self::Taken,
            (Self::Given | Self::Taken | Self::Both, _) => Self::Both,
        };
    }

    fn is_given(self) -> bool {
        matches!(self, Self::Given | Self::Both)
    }
}

/// What was found in types.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Content {
    /// The system effects.
    effects: BTreeMap<String, Sides>,
    /// The type parameters of the declaration around them.
    parameters: BTreeMap<ParamId, Sides>,
}

/// Finds what declarations give.
pub(super) struct Given<'context, 'project, 'program> {
    project: &'context Project<'project>,
    context: &'context Context<'program>,
    /// The implementations that someone wrote.
    written: Vec<&'program Signature>,
    /// The content of each type and effect that was mentioned, seen as something that is given.
    contents: UnorderedMap<ItemId, Content>,
    /// The types and effects that were mentioned, in this order.
    mentioned: Vec<ItemId>,
}

impl<'context, 'project, 'program> Given<'context, 'project, 'program> {
    pub(super) fn new(
        project: &'context Project<'project>,
        context: &'context Context<'program>,
        written: Vec<&'program Signature>,
    ) -> Self {
        Self {
            project,
            context,
            written,
            contents: UnorderedMap::default(),
            mentioned: Vec::new(),
        }
    }

    /// The system effects that a function, a value, or an implementation gives, sorted. Other
    /// declarations have no code.
    pub(super) fn by(&mut self, signature: &Signature) -> BTreeSet<String> {
        let known = self.mentioned.len();
        let mut found = Content::default();
        self.declaration(signature, &mut found);
        if self.mentioned.len() > known {
            self.settle(known);
            found = Content::default();
            self.declaration(signature, &mut found);
        }
        let given = found
            .effects
            .into_iter()
            .filter(|(_, sides)| sides.is_given());
        given.map(|(name, _)| name).collect()
    }

    /// Finds the content of the types and effects from this place in the list on, and of those that
    /// they mention. Types can contain each other, so it looks at them until nothing is new. What
    /// was there before does not mention them, or it would have been looked at with them.
    fn settle(&mut self, known: usize) {
        loop {
            let mut is_new = false;
            let mut index = known;
            while let Some(item) = self.mentioned.get(index).copied() {
                let content = self.content_of(item);
                if self.contents.get(&item) != Some(&content) {
                    self.contents.insert(item, content);
                    is_new = true;
                }
                index += 1;
            }
            if !is_new {
                return;
            }
        }
    }

    /// What is in the declaration of a type or an effect.
    fn content_of(&mut self, item: ItemId) -> Content {
        let mut found = Content::default();
        let context = self.context;
        let Some(signature) = (context.signatures)(item) else {
            return found;
        };
        // Others cannot call what is in an `opaque` type, only the functions of its module.
        if self.is_opaque(item) {
            for position in 0..signature.generics.len() {
                found.parameters.insert(ParamId::new(position), Sides::Both);
            }
            return found;
        }
        match &signature.kind {
            SignatureKind::Type(definition, _) => {
                for ty in types_in(definition) {
                    self.ty(signature, ty, Sides::Given, &mut found);
                }
            }
            SignatureKind::Effect(operations) => self.operations(signature, operations, &mut found),
            SignatureKind::Function(_)
            | SignatureKind::Const(_)
            | SignatureKind::Test
            | SignatureKind::Trait(_)
            | SignatureKind::TraitName(_)
            | SignatureKind::Impl(_)
            | SignatureKind::EffectName(_)
            | SignatureKind::Unsupported => {}
        }
        found
    }

    fn is_opaque(&self, item: ItemId) -> bool {
        let item = self.project.item(item);
        item.is_some_and(|item| matches!(item.kind, ItemKind::Type(_, Abstraction::Opaque)))
    }

    /// Whoever performs an operation gives its arguments to the handler, and gets its result from
    /// there.
    fn operations(&mut self, signature: &Signature, operations: &[Operation], found: &mut Content) {
        for operation in operations {
            self.bounds(signature, &operation.generics, found);
            for parameter in &operation.function.parameters {
                self.ty(signature, parameter.ty, Sides::Given, found);
            }
            self.ty(signature, operation.function.result, Sides::Taken, found);
            self.row(signature, &operation.function.effects, Sides::Both, found);
        }
    }

    fn declaration(&mut self, signature: &Signature, found: &mut Content) {
        match &signature.kind {
            SignatureKind::Function(function) => self.function(signature, function, found),
            SignatureKind::Const(ty) => self.ty(signature, *ty, Sides::Given, found),
            SignatureKind::Impl(implementation) => {
                self.implementation(signature, implementation, found);
            }
            SignatureKind::Type(..)
            | SignatureKind::Effect(_)
            | SignatureKind::Trait(_)
            | SignatureKind::Test
            | SignatureKind::EffectName(_)
            | SignatureKind::TraitName(_)
            | SignatureKind::Unsupported => {}
        }
    }

    fn function(
        &mut self,
        signature: &Signature,
        function: &FunctionSignature,
        found: &mut Content,
    ) {
        self.bounds(signature, &signature.generics, found);
        for parameter in &function.parameters {
            self.ty(signature, parameter.ty, Sides::Taken, found);
        }
        self.ty(signature, function.result, Sides::Given, found);
        self.row(signature, &function.effects, Sides::Given, found);
    }

    /// The types that it chooses, and all of its functions: those that it writes, those with code in
    /// the trait, and those of the type inside if it comes from `deriving` on an `opaque` type
    /// (MOD-17).
    fn implementation(
        &mut self,
        signature: &Signature,
        implementation: &Implementation,
        found: &mut Content,
    ) {
        self.bindings(signature, &implementation.types, found);
        let context = self.context;
        for member in &implementation.members {
            self.function_at(member.item, found);
        }
        let of = implementation.of.ok().and_then(context.signatures);
        if let Some(SignatureKind::Trait(declared)) = of.map(|of| &of.kind) {
            let is_own = |name| implementation.members.iter().any(|own| own.name == name);
            for member in &declared.members {
                if !is_own(member.name) {
                    self.function_at(member.item, found);
                }
            }
        }
        for (other, types) in self.chosen_inside(signature) {
            self.bindings(other, types, found);
        }
    }

    fn function_at(&mut self, item: ItemId, found: &mut Content) {
        let context = self.context;
        if let Some(signature) = (context.signatures)(item)
            && let SignatureKind::Function(function) = &signature.kind
        {
            self.function(signature, function, found);
        }
    }

    /// The types that an implementation from `deriving` on an `opaque` type takes over: those that
    /// the implementations of the same trait choose which can be the one of the type inside. Which
    /// one it is exactly is only known to the type checker, so more can be found than are used.
    fn chosen_inside(
        &self,
        signature: &Signature,
    ) -> Vec<(&'program Signature, &'program [Binding])> {
        let SignatureKind::Impl(derived) = &signature.kind else {
            return Vec::new();
        };
        let Some(inside) = derived.inside else {
            return Vec::new();
        };
        let alias_of = |item| shapes::alias_of(self.context.signatures, item);
        let mut own = signature.clone();
        let inside = shapes::expand(&mut own, inside, &alias_of);
        let inside = &own.types[inside].content;
        let mut chosen = Vec::new();
        for other in &self.written {
            let SignatureKind::Impl(implementation) = &other.kind else {
                continue;
            };
            let mut expanded = (*other).clone();
            let target = shapes::expand(&mut expanded, implementation.target, &alias_of);
            let target = &expanded.types[target].content;
            if implementation.of == derived.of && can_be(inside, target) {
                chosen.push((*other, implementation.types.as_slice()));
            }
        }
        chosen
    }

    /// The types that the bounds of type parameters fix. How the trait uses them is not looked at, so
    /// they count for both sides.
    fn bounds(&mut self, signature: &Signature, generics: &[Generic], found: &mut Content) {
        let bounds = generics.iter().flat_map(|generic| &generic.bounds);
        for bound in bounds {
            self.bindings(signature, &bound.bindings, found);
        }
    }

    fn bindings(&mut self, signature: &Signature, bindings: &[Binding], found: &mut Content) {
        for binding in bindings {
            self.ty(signature, binding.ty, Sides::Both, found);
        }
    }

    fn ty(&mut self, signature: &Signature, ty: TypeId, sides: Sides, found: &mut Content) {
        match &signature.types[ty].content {
            TypeRef::Error(_) | TypeRef::Primitive(_) => {}
            TypeRef::Param(parameter) => {
                found.parameters.entry(*parameter).or_default().add(sides);
            }
            TypeRef::Associated(parameter, _) => {
                let of_parameter = found.parameters.entry(*parameter).or_default();
                of_parameter.add(Sides::Both);
            }
            TypeRef::Array(element) | TypeRef::Own(element) | TypeRef::WithModes(_, element) => {
                self.ty(signature, *element, sides, found);
            }
            TypeRef::Chosen(own, _, name) => {
                self.ty(signature, *own, sides, found);
                for other in self.written.clone() {
                    let SignatureKind::Impl(implementation) = &other.kind else {
                        continue;
                    };
                    let types = implementation.types.iter();
                    let chosen = types.filter(|binding| binding.name == *name);
                    for binding in chosen {
                        self.ty(other, binding.ty, Sides::Both, found);
                    }
                }
            }
            TypeRef::Named(item, arguments) => {
                let content = self.content(*item).seen_from(sides);
                self.with_arguments(signature, arguments, &content, found);
            }
            TypeRef::Tuple(parts) => {
                for part in parts {
                    self.ty(signature, *part, sides, found);
                }
            }
            TypeRef::Function(function) => {
                for parameter in &function.parameters {
                    let sides = sides.of(Sides::Taken);
                    self.ty(signature, *parameter, sides, found);
                }
                self.ty(signature, function.result, sides, found);
                self.row(signature, &function.effects, sides, found);
            }
            TypeRef::Row(row) => self.row(signature, row, sides, found),
        }
    }

    fn row(&mut self, signature: &Signature, row: &Row, sides: Sides, found: &mut Content) {
        if let Some(variable) = row.variable {
            found.parameters.entry(variable).or_default().add(sides);
        }
        for effect in &row.effects {
            if self.context.is_system_effect(effect.effect) {
                let name = self.project.text(effect.effect.name);
                found.effects.entry(name).or_default().add(sides);
            } else {
                let content = self.content(effect.effect).seen_from(sides);
                self.with_arguments(signature, &effect.arguments, &content, found);
            }
        }
    }

    /// What is in a type or an effect, as far as it is known.
    fn content(&mut self, item: ItemId) -> Content {
        if let Some(content) = self.contents.get(&item) {
            return content.clone();
        }
        self.mentioned.push(item);
        self.contents.insert(item, Content::default());
        Content::default()
    }

    /// Adds the `content` of a type or an effect whose type parameters stand for `arguments`.
    fn with_arguments(
        &mut self,
        signature: &Signature,
        arguments: &[TypeId],
        content: &Content,
        found: &mut Content,
    ) {
        for (name, sides) in &content.effects {
            found.effects.entry(name.clone()).or_default().add(*sides);
        }
        for (position, argument) in arguments.iter().enumerate() {
            // What is not used in the type is looked at too: it may turn out later that it is.
            let sides = content.parameters.get(&ParamId::new(position));
            self.ty(
                signature,
                *argument,
                sides.copied().unwrap_or_default(),
                found,
            );
        }
    }
}

impl Content {
    /// The same in a type that is on these sides.
    fn seen_from(mut self, sides: Sides) -> Self {
        let effects = self.effects.values_mut();
        for inside in effects.chain(self.parameters.values_mut()) {
            *inside = sides.of(*inside);
        }
        self
    }
}

/// The types that a type consists of.
fn types_in(definition: &TypeDefinition) -> Vec<TypeId> {
    match definition {
        TypeDefinition::Record(fields) => fields.iter().map(|field| field.ty).collect(),
        TypeDefinition::Alias(ty) | TypeDefinition::Wrapper(ty) => vec![*ty],
        TypeDefinition::Sum(variants) => {
            let types = variants.iter().flat_map(|variant| match &variant.payload {
                Payload::Nothing => Vec::new(),
                Payload::Positional(types) => types.clone(),
                Payload::Labeled(fields) => fields.iter().map(|field| field.ty).collect(),
            });
            types.collect()
        }
    }
}

/// Whether an implementation for `target` can be the one for the type `inside`, going by the
/// outermost part of the two types.
fn can_be(inside: &TypeRef, target: &TypeRef) -> bool {
    if matches!(target, TypeRef::Param(_)) {
        return true;
    }
    if let (TypeRef::Named(one, _), TypeRef::Named(other, _)) = (inside, target) {
        return one == other;
    }
    if let (TypeRef::Primitive(one), TypeRef::Primitive(other)) = (inside, target) {
        return one == other;
    }
    mem::discriminant(inside) == mem::discriminant(target)
}
