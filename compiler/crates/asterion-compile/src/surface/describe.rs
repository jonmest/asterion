//! Describes the APIs of a package from the signatures of its declarations (PRG-25).

use std::collections::BTreeMap;

use asterion_resolve::{
    Item, NameStyle, Operation, Outside, PackageId, Payload as Contents, Sent, Signature,
    SignatureKind, Takes, TypeDefinition, TypeId, TypeRef,
};
use asterion_span::ItemId;
use asterion_spec::library;

use crate::files::connections::declared;
use crate::project::Resolved;
use crate::surface::public::View;
use crate::surface::wire::{
    Answer, Api, Apis, Call, Checked, Declared, Field, Payload, Place, Record, Shape, Sum, Ty,
    Unread, Variant,
};
use crate::surface::{names, sources};

/// The names of the types of the standard library whose JSON can be `null`, so that a field of
/// one of them may be missing (TYP-39).
const NULLABLE: [&str; 3] = ["Option", "Unit", "Value"];

/// How deep aliases are followed.
const DEPTH: usize = 32;

/// The APIs of the package: its effects with `deriving (Remote)` outside of test files.
pub(crate) fn apis(view: View<'_>, declarations: &[Resolved<'_>]) -> Apis {
    let by_hand = by_hand(view, declarations);
    let mut apis = Apis::default();
    for declaration in declarations {
        let id = declaration.item;
        let file = id.file;
        if view.modules.package_of(file) != PackageId::PROGRAM || view.modules.is_test_file(file) {
            continue;
        }
        let SignatureKind::Effect(operations) = &declaration.signature.kind else {
            continue;
        };
        let syntax = view.project.file(file).syntax();
        let value = declared::api_of(syntax);
        let is_derived = operations
            .iter()
            .any(|operation| operation.sent != Sent::Nothing);
        if !is_derived && value.is_none() {
            continue;
        }
        let read = value.as_ref().and_then(declared::Api::read);
        let mut describer = Describer {
            view,
            by_hand: &by_hand,
            waiting: Vec::new(),
            api: Api::default(),
        };
        let place = match (&value, &read) {
            (Some(_), Some(api)) => Ok(Place {
                path: api.path.clone(),
                version: api.version.clone(),
            }),
            (Some(_), None) => Err(Unread::OtherShape),
            (None, _) => sources::place(view, file),
        };
        match place {
            Ok(place) => describer.api.place = Some(place),
            Err(unread) => describer.api.unread = Some(unread),
        }
        if value.is_some() {
            describer.declared(declaration.signature, operations, &read.unwrap_or_default());
        } else {
            describer.effect(declaration.signature, operations);
        }
        apis.apis.insert(view.name(id), describer.finish());
    }
    apis
}

/// An implementation of `Encode` or `Decode` that is written by hand.
struct Hand {
    /// The type that it is for.
    target: ItemId,
    implementation: ItemId,
}

/// The implementations of `Encode` and `Decode` outside of the standard library that are written
/// by hand.
fn by_hand(view: View<'_>, declarations: &[Resolved<'_>]) -> Vec<Hand> {
    let mut found = Vec::new();
    for declaration in declarations {
        let id = declaration.item;
        if view.modules.package_of(id.file) == PackageId::LIBRARY {
            continue;
        }
        let SignatureKind::Impl(implementation) = &declaration.signature.kind else {
            continue;
        };
        let is_derived = view.project.item(id).is_none_or(Item::is_derived);
        let Ok(of) = implementation.of else {
            continue;
        };
        let is = |known| view.modules.is(of, known, view.project.symbols);
        let is_json = is(library::names::ENCODE) || is(library::names::DECODE);
        let target = &declaration.signature.types[implementation.target].content;
        if let TypeRef::Named(target, _) = target
            && is_json
            && !is_derived
        {
            found.push(Hand {
                target: *target,
                implementation: id,
            });
        }
    }
    found
}

/// Describes one API.
struct Describer<'program, 'hand> {
    view: View<'program>,
    by_hand: &'hand [Hand],
    /// Types that were reached and may not be described yet.
    waiting: Vec<ItemId>,
    api: Api,
}

impl Describer<'_, '_> {
    fn effect(&mut self, signature: &Signature, operations: &[Operation]) {
        for operation in operations {
            let name = wire_name(&self.view.project.text(operation.name));
            let parameters = operation.function.parameters.iter();
            let parameters = parameters.map(|parameter| Field {
                name: self.view.project.text(parameter.name),
                ty: self.ty(signature, parameter.ty),
                may_be_missing: false,
            });
            let mut parameters: Vec<_> = parameters.collect();
            parameters.sort_by(|left, right| left.name.cmp(&right.name));
            let (answer, result) = match operation.sent {
                Sent::Values => (Answer::Stream, self.stream_values(signature, operation)),
                Sent::Answer | Sent::Nothing => {
                    (Answer::One, self.ty(signature, operation.function.result))
                }
            };
            let failure = operation
                .function
                .effects
                .effects
                .iter()
                .find_map(|effect| {
                    let is_fail = self.view.name(effect.effect) == "Fail";
                    is_fail.then(|| effect.arguments.first().copied())?
                });
            let failure = failure.map(|failure| self.ty(signature, failure));
            let call = Call {
                only_reads: operation.only_reads,
                parameters,
                answer,
                result,
                failure,
            };
            self.api.calls.insert(name, call);
        }
        while let Some(item) = self.waiting.pop() {
            self.declaration(item);
        }
    }

    /// The operations of an effect whose failures are results (PRG-20).
    fn declared(&mut self, signature: &Signature, operations: &[Operation], api: &declared::Api) {
        for operation in operations {
            let name = self.view.project.text(operation.name);
            let parameters = operation.function.parameters.iter();
            let parameters = parameters.map(|parameter| Field {
                name: self.view.project.text(parameter.name),
                ty: self.ty(signature, parameter.ty),
                may_be_missing: false,
            });
            let mut parameters: Vec<_> = parameters.collect();
            parameters.sort_by(|left, right| left.name.cmp(&right.name));
            let given = self.ty(signature, operation.function.result);
            let (answer, result, failure) = match given {
                Ty::Named { name, arguments } => match (name.as_str(), &arguments[..]) {
                    ("Feed", [value]) => (Answer::Stream, value.clone(), None),
                    ("Result", [value, failure]) => {
                        (Answer::One, value.clone(), Some(failure.clone()))
                    }
                    _ => (Answer::One, Ty::Named { name, arguments }, None),
                },
                Ty::Param(_) | Ty::Tuple(_) => (Answer::One, given, None),
            };
            let call = Call {
                only_reads: api.only_reads(&name),
                parameters,
                answer,
                result,
                failure,
            };
            self.api.calls.insert(name, call);
        }
        while let Some(item) = self.waiting.pop() {
            self.declaration(item);
        }
    }

    /// The type of the values of `Feed[T]`, the result of an operation (PRG-24).
    fn stream_values(&mut self, signature: &Signature, operation: &Operation) -> Ty {
        let result = operation.function.result;
        if let TypeRef::Named(_, arguments) = &signature.types[result].content
            && let [value] = &arguments[..]
        {
            return self.ty(signature, *value);
        }
        self.ty(signature, result)
    }

    fn ty(&mut self, signature: &Signature, id: TypeId) -> Ty {
        let view = self.view;
        match &signature.types[id].content {
            TypeRef::Error(_)
            | TypeRef::Associated(..)
            | TypeRef::Chosen(..)
            | TypeRef::Function(_)
            | TypeRef::Row(_) => Ty::named("?", Vec::new()),
            TypeRef::Primitive(primitive) => Ty::named(primitive.name(), Vec::new()),
            TypeRef::Array(element) => Ty::named("Array", vec![self.ty(signature, *element)]),
            TypeRef::Named(item, arguments) => {
                let arguments = arguments.iter();
                let arguments = arguments.map(|argument| self.ty(signature, *argument));
                let arguments = arguments.collect();
                if view.modules.package_of(item.file) == PackageId::LIBRARY {
                    Ty::named(view.project.text(item.name), arguments)
                } else {
                    self.waiting.push(*item);
                    Ty::named(view.name(*item), arguments)
                }
            }
            TypeRef::Param(parameter) => Ty::Param(parameter.position()),
            TypeRef::Own(inner) | TypeRef::WithModes(_, inner) => self.ty(signature, *inner),
            TypeRef::Tuple(parts) => {
                let parts = parts.iter().map(|part| self.ty(signature, *part));
                Ty::Tuple(parts.collect())
            }
        }
    }

    /// Describes a type of the package or of another package, once.
    fn declaration(&mut self, item: ItemId) {
        let view = self.view;
        let name = view.name(item);
        if self.api.types.contains_key(&name) {
            return;
        }
        let Some(signature) = (view.signatures)(item) else {
            return;
        };
        let SignatureKind::Type(definition, derived) = &signature.kind else {
            return;
        };
        let hand = self.by_hand.iter().filter(|hand| hand.target == item);
        let hand: Vec<_> = hand.map(|hand| hand.implementation).collect();
        let shape = if hand.is_empty() {
            let json = names::of_json(view, derived);
            let inner = self.definition(signature, definition, json.outside);
            match json.function {
                Some(function) => {
                    let function = view.project.text(function);
                    let found = sources::function_named(view, item.file, &function);
                    Shape::Checked(Box::new(Checked {
                        inner,
                        function: found.map_or(function, |found| view.name(found)),
                        hash: found.map_or_else(
                            || "?".to_owned(),
                            |found| sources::function_hash(view, found),
                        ),
                    }))
                }
                None => inner,
            }
        } else {
            Shape::ByHand(sources::declarations_hash(view, &hand))
        };
        let generics = signature.generics.len();
        self.api.types.insert(name, Declared { generics, shape });
    }

    fn definition(
        &mut self,
        signature: &Signature,
        definition: &TypeDefinition,
        outside: Outside,
    ) -> Shape {
        let (project, symbols) = (self.view.project, self.view.project.symbols);
        let style = outside.style;
        match definition {
            TypeDefinition::Record(fields) => Shape::Record(Record {
                ignores_unknown: outside.ignores_unknown,
                fields: self.fields(signature, fields, style),
            }),
            TypeDefinition::Sum(variants) => {
                let (named, others): (Vec<_>, Vec<_>) = variants
                    .iter()
                    .partition(|it| it.takes != Ok(Takes::AllOthers));
                let named = named.into_iter().map(|variant| Variant {
                    name: project.text(variant.outside(style, symbols)),
                    payload: match &variant.payload {
                        // Values without names have no JSON, which the type reports (TYP-26).
                        Contents::Nothing | Contents::Positional(_) => Payload::Nothing,
                        Contents::Labeled(fields) => {
                            Payload::Labeled(self.fields(signature, fields, style))
                        }
                    },
                });
                let mut variants: Vec<_> = named.collect();
                variants.sort_by(|left, right| left.name.cmp(&right.name));
                variants.extend(others.iter().map(|_| Variant {
                    name: String::new(),
                    payload: Payload::OtherNames,
                }));
                Shape::Sum(Sum {
                    ignores_unknown: outside.ignores_unknown,
                    tag: outside.tag.map(|tag| project.text(tag)),
                    variants,
                })
            }
            TypeDefinition::Alias(ty) | TypeDefinition::Wrapper(ty) => {
                Shape::Alias(self.ty(signature, *ty))
            }
        }
    }

    /// Fields sorted by their names for the outside, because JSON finds a field by its name.
    fn fields(
        &mut self,
        signature: &Signature,
        fields: &[asterion_resolve::Field],
        style: Option<NameStyle>,
    ) -> Vec<Field> {
        let project = self.view.project;
        let fields = fields.iter().map(|field| Field {
            name: project.text(field.outside(style, project.symbols)),
            ty: self.ty(signature, field.ty),
            may_be_missing: false,
        });
        let mut fields: Vec<_> = fields.collect();
        fields.sort_by(|left, right| left.name.cmp(&right.name));
        fields
    }

    /// The API, with `?` on each field that may be missing, now that all types are known.
    fn finish(mut self) -> Api {
        let types = self.api.types.clone();
        let mark = |fields: &mut Vec<Field>| {
            for field in fields {
                field.may_be_missing = is_nullable(&types, &field.ty, 0);
            }
        };
        for call in self.api.calls.values_mut() {
            mark(&mut call.parameters);
        }
        for declared in self.api.types.values_mut() {
            mark_shape(&mut declared.shape, &mark);
        }
        self.api
    }
}

fn mark_shape(shape: &mut Shape, mark: &impl Fn(&mut Vec<Field>)) {
    match shape {
        Shape::Record(record) => mark(&mut record.fields),
        Shape::Sum(sum) => {
            for variant in &mut sum.variants {
                if let Payload::Labeled(fields) = &mut variant.payload {
                    mark(fields);
                }
            }
        }
        Shape::Checked(checked) => mark_shape(&mut checked.inner, mark),
        Shape::Alias(_) | Shape::ByHand(_) => {}
    }
}

/// Whether the JSON of a type can be `null`, so that a field of it may be missing (TYP-39).
pub(crate) fn is_nullable(types: &BTreeMap<String, Declared>, ty: &Ty, depth: usize) -> bool {
    let Ty::Named { name, .. } = ty else {
        return false;
    };
    if NULLABLE.contains(&name.as_str()) {
        return true;
    }
    match types.get(name).map(|declared| &declared.shape) {
        Some(Shape::Alias(inner)) if depth < DEPTH => is_nullable(types, inner, depth + 1),
        Some(_) | None => false,
    }
}

/// The name of an operation in the path of a call: that of its variant in lower case with `_`
/// between its words, as `std/net/remote` writes it (PRG-21).
fn wire_name(operation: &str) -> String {
    let mut written = String::new();
    for part in operation.split('_') {
        let mut characters = part.chars();
        if let Some(first) = characters.next() {
            for character in first.to_uppercase().chain(characters) {
                let lower: String = character.to_lowercase().collect();
                if lower != character.to_string() && !written.is_empty() {
                    written.push('_');
                }
                written.push_str(&lower);
            }
        }
    }
    written
}
