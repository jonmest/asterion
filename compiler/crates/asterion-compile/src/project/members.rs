//! What can follow a dot (EXP-39, EXP-40): the public names of a module, the operations of an
//! effect, the functions of a type, and the fields and functions of a value.

use asterion_resolve::{
    Definition, FunctionSignature, Implementation, Item, ItemKind, Signature, SignatureKind,
    TypeDefinition, TypeId, TypeRef,
};
use asterion_span::{FileId, ItemId, TextRange, TextSize};
use asterion_spec::library::paths;

use crate::project::completion::{Asked, Owner};
use crate::project::editor::candidate::{Candidate, CandidateKind, Found};

/// Whether the functions of a type are those that it can be the first argument of, as for
/// `value.name()`, or those that take or give it, as for `Type.name()`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Value,
    Type,
}

/// What can follow `name.`, where `name` ends at `end` and is a module, a type, an effect, or a
/// trait. `None` if it is something else, such as a variable.
pub(crate) fn of_name(asked: &Asked<'_>, end: TextSize) -> Option<Vec<Candidate>> {
    let before = asked.text.get(..usize::from(end))?;
    let word = before
        .rsplit(|character: char| !character.is_alphanumeric() && character != '_')
        .next()?;
    let start = before.len().checked_sub(word.len())?;
    let is_part_of_path = before.get(..start).is_some_and(|text| text.ends_with('.'));
    let range = TextRange::new(TextSize::try_from(start).ok()?, end);
    if word.is_empty() || is_part_of_path || asked.is_variable(range) {
        return None;
    }
    let symbol = asked.kept.symbols.find(word)?;
    let definition = asked.with_names(|names| names.find(symbol)).flatten()?;
    of_definition(asked, definition)
}

/// What can follow the name of a declaration that the file could import, and a dot.
pub(crate) fn of_item(asked: &Asked<'_>, item: &Item) -> Vec<Candidate> {
    let definition = match item.kind {
        ItemKind::Type(..) => Definition::Type(item.id),
        ItemKind::Trait => Definition::Trait(item.id),
        ItemKind::Effect(_) | ItemKind::EffectAlias => Definition::Effect(item.id),
        ItemKind::Function
        | ItemKind::ExternFunction(_)
        | ItemKind::Const
        | ItemKind::TraitFunction { .. }
        | ItemKind::ImplFunction
        | ItemKind::Impl
        | ItemKind::Test => return Vec::new(),
    };
    of_definition(asked, definition).unwrap_or_default()
}

fn of_definition(asked: &Asked<'_>, definition: Definition) -> Option<Vec<Candidate>> {
    let found = match definition {
        Definition::Module(file) => module(asked, file),
        Definition::Type(item) => functions(asked, Owner::Named(item), Form::Type),
        Definition::Primitive(primitive) => {
            functions(asked, Owner::Primitive(primitive), Form::Type)
        }
        Definition::Array => functions(asked, Owner::Array, Form::Type),
        Definition::Effect(item) => effect(asked, item),
        Definition::Trait(item) => trait_functions(asked, item, Form::Type),
        Definition::Function(_) | Definition::Const(_) | Definition::Error(_) => return None,
    };
    Some(found)
}

/// The fields of a value of a type, and the functions that can be called on it.
pub(crate) fn of_value(asked: &Asked<'_>, owner: Owner) -> Vec<Candidate> {
    let mut found = Found::default();
    if let Owner::Named(item) = owner {
        for field in fields(asked, item) {
            found.add(field);
        }
    }
    for function in functions(asked, owner, Form::Value) {
        found.add(function);
    }
    found.all
}

/// The variants of a sum type that the file that asks can see.
pub(crate) fn variants(asked: &Asked<'_>, item: ItemId) -> Vec<Candidate> {
    let Some(declared) = asked.item(item) else {
        return Vec::new();
    };
    let variants = declared.variants(asked.from).iter();
    let variants = variants.map(|variant| {
        let name = asked.text_of(*variant);
        asked.candidate(item, Some(&name), CandidateKind::Variant)
    });
    variants.flatten().collect()
}

/// The declaration that a name in a module refers to, and what it is.
pub(crate) fn declared(definition: Definition) -> Option<(ItemId, CandidateKind)> {
    match definition {
        Definition::Function(item) => Some((item, CandidateKind::Function)),
        Definition::Const(item) => Some((item, CandidateKind::Value)),
        Definition::Type(item) => Some((item, CandidateKind::Type)),
        Definition::Trait(item) => Some((item, CandidateKind::Trait)),
        Definition::Effect(item) => Some((item, CandidateKind::Effect)),
        Definition::Module(_)
        | Definition::Primitive(_)
        | Definition::Array
        | Definition::Error(_) => None,
    }
}

/// The names of a module that the file that asks can use.
pub(crate) fn module(asked: &Asked<'_>, file: FileId) -> Vec<Candidate> {
    let usable = asked.given_by(file).into_iter();
    let usable = usable.filter(|item| item.has_own_name());
    let candidates = usable.filter_map(|item| {
        let kind = match &item.kind {
            ItemKind::Function | ItemKind::ExternFunction(_) => CandidateKind::Function,
            ItemKind::Const => CandidateKind::Value,
            ItemKind::Type(..) => CandidateKind::Type,
            ItemKind::Trait => CandidateKind::Trait,
            ItemKind::Effect(_) | ItemKind::EffectAlias => CandidateKind::Effect,
            ItemKind::TraitFunction { .. }
            | ItemKind::ImplFunction
            | ItemKind::Impl
            | ItemKind::Test => {
                return None;
            }
        };
        asked.candidate(item.id, None, kind)
    });
    candidates.collect()
}

/// The operations of an effect, the functions that `deriving (Remote)` wrote for it, and those of
/// its module that have the effect (EXP-40).
fn effect(asked: &Asked<'_>, effect: ItemId) -> Vec<Candidate> {
    let mut found = Vec::new();
    let operations = match asked.item(effect).map(|item| &item.kind) {
        Some(ItemKind::Effect(operations)) => &operations[..],
        _ => &[],
    };
    for operation in operations {
        let name = asked.text_of(*operation);
        found.extend(asked.candidate(effect, Some(&name), CandidateKind::Operation));
    }
    let homes = asked.kept.modules.homes(effect);
    let items = homes.flat_map(|home| asked.given_by(home));
    // `deriving` also writes types, and implementations that have no name to write after the dot.
    let functions = items.filter(|item| {
        let has_effect = || {
            !operations.contains(&item.id.name)
                && asked.signature(item.id).is_some_and(|it| has(it, effect))
        };
        matches!(item.kind, ItemKind::Function | ItemKind::ExternFunction(_))
            && item.written_for.map_or_else(has_effect, |of| of == effect)
    });
    let mut seen = Vec::new();
    for item in functions {
        if seen.contains(&item.id) {
            continue;
        }
        seen.push(item.id);
        let candidate = asked.candidate(item.id, None, CandidateKind::Function);
        found.extend(candidate.map(|candidate| Candidate {
            // What was written is named after its effect, as in `Board.exchange`.
            label: last_part(&candidate.label).to_owned(),
            ..candidate
        }));
    }
    found
}

fn last_part(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// The fields of a record that the file that asks can see.
pub(crate) fn fields(asked: &Asked<'_>, item: ItemId) -> Vec<Candidate> {
    let is_open = asked
        .item(item)
        .is_some_and(|declared| declared.is_open_to(asked.from));
    let Some(signature) = asked.signature(item).filter(|_| is_open) else {
        return Vec::new();
    };
    let SignatureKind::Type(TypeDefinition::Record(fields), _) = &signature.kind else {
        return Vec::new();
    };
    let fields = fields.iter().map(|field| {
        let name = asked.text_of(field.name);
        asked.candidate(item, Some(&name), CandidateKind::Field)
    });
    fields.flatten().collect()
}

/// The functions of the module of a type, and those of the traits that it implements and that
/// the file that asks can name.
fn functions(asked: &Asked<'_>, owner: Owner, form: Form) -> Vec<Candidate> {
    let mut found = Found::default();
    for module in homes(asked, owner) {
        let usable = asked.given_by(module).into_iter();
        let usable = usable.filter(|item| {
            matches!(item.kind, ItemKind::Function | ItemKind::ExternFunction(_))
                && item.written_for.is_none()
        });
        for item in usable {
            let signature = asked.signature(item.id);
            let fits = signature.is_some_and(|it| match form {
                Form::Value => takes(it, owner),
                Form::Type => takes_or_gives(it, owner),
            });
            if fits && let Some(candidate) = asked.candidate(item.id, None, CandidateKind::Function)
            {
                found.add(candidate);
            }
        }
    }
    for implemented in implemented(asked, owner) {
        for function in trait_functions(asked, implemented, form) {
            found.add(function);
        }
    }
    found.all
}

/// The modules with the functions of a type: its own ones, the one that declares it, or that of a
/// built-in type, and then the indexes that pass the type on (EXP-39).
fn homes(asked: &Asked<'_>, owner: Owner) -> Vec<FileId> {
    let modules = &asked.kept.modules;
    let mut homes = Vec::new();
    match owner {
        Owner::Named(item) => {
            // [MOD-41]
            homes.extend(modules.of_library_type(item.file, &asked.text_of(item.name)));
            for home in modules.homes(item) {
                if !homes.contains(&home) {
                    homes.push(home);
                }
            }
        }
        Owner::Primitive(primitive) => {
            homes.extend(primitive.module().and_then(|path| modules.find(path)));
        }
        Owner::Array => homes.extend(modules.find(paths::ARRAY)),
    }
    homes
}

/// Whether a function takes a value of the type as its first argument, or a value of any type.
fn takes(signature: &Signature, owner: Owner) -> bool {
    let SignatureKind::Function(FunctionSignature { parameters, .. }) = &signature.kind else {
        return false;
    };
    let first = parameters.first();
    first.is_some_and(|first| is_for(signature, first.ty, owner))
}

/// Whether a function takes or gives a value of the type, also inside of another type (EXP-40).
fn takes_or_gives(signature: &Signature, owner: Owner) -> bool {
    let SignatureKind::Function(function) = &signature.kind else {
        return false;
    };
    let mut left: Vec<TypeId> = function.parameters.iter().map(|one| one.ty).collect();
    left.push(function.result);
    while let Some(ty) = left.pop() {
        match &signature.types[ty].content {
            TypeRef::Named(item, _) if owner == Owner::Named(*item) => return true,
            TypeRef::Primitive(primitive) if owner == Owner::Primitive(*primitive) => return true,
            TypeRef::Array(_) if owner == Owner::Array => return true,
            TypeRef::Named(_, inside) | TypeRef::Tuple(inside) => left.extend(inside),
            TypeRef::Array(inside) | TypeRef::WithModes(_, inside) | TypeRef::Own(inside) => {
                left.push(*inside);
            }
            TypeRef::Function(function) => {
                left.extend(&function.parameters);
                left.push(function.result);
            }
            TypeRef::Primitive(_)
            | TypeRef::Param(_)
            | TypeRef::Error(_)
            | TypeRef::Associated(..)
            | TypeRef::Chosen(..)
            | TypeRef::Row(_) => {}
        }
    }
    false
}

/// Whether a function has an effect.
fn has(signature: &Signature, effect: ItemId) -> bool {
    let SignatureKind::Function(function) = &signature.kind else {
        return false;
    };
    let effects = &function.effects.effects;
    effects.iter().any(|used| used.effect == effect)
}

/// Whether a type in a signature is the type of the owner, or a type parameter.
fn is_for(signature: &Signature, ty: TypeId, owner: Owner) -> bool {
    match &signature.types[ty].content {
        TypeRef::Named(item, _) => owner == Owner::Named(*item),
        TypeRef::Primitive(primitive) => owner == Owner::Primitive(*primitive),
        TypeRef::Array(_) => owner == Owner::Array,
        TypeRef::Param(_) => true,
        TypeRef::WithModes(_, inner) | TypeRef::Own(inner) => is_for(signature, *inner, owner),
        TypeRef::Error(_)
        | TypeRef::Associated(..)
        | TypeRef::Chosen(..)
        | TypeRef::Tuple(_)
        | TypeRef::Function(_)
        | TypeRef::Row(_) => false,
    }
}

/// The traits that the type implements and that the file that asks can name, without
/// implementations for every type.
fn implemented(asked: &Asked<'_>, owner: Owner) -> Vec<ItemId> {
    let mut traits = all_implemented(asked, owner);
    traits.retain(|of| is_nameable(asked, *of));
    traits
}

/// The traits that the type implements and that the file could name after an import.
pub(crate) fn traits_to_import(asked: &Asked<'_>, owner: Owner) -> Vec<ItemId> {
    let mut traits = all_implemented(asked, owner);
    traits.retain(|of| {
        let item = asked.item(*of);
        let is_visible = item.is_some_and(|item| item.visible_to(asked.from, &asked.kept.modules));
        is_visible && !is_nameable(asked, *of)
    });
    traits
}

fn is_nameable(asked: &Asked<'_>, of: ItemId) -> bool {
    let named = asked.with_names(|names| names.can_name_trait(of, asked.from));
    named.unwrap_or(false)
}

/// The functions of a trait that are called on a value.
pub(crate) fn functions_on_value(asked: &Asked<'_>, of: ItemId) -> Vec<Candidate> {
    trait_functions(asked, of, Form::Value)
}

/// Whether a function of a module is found after a dot, because its first argument has a type of
/// that module, or a type whose functions the module has.
pub(crate) fn is_called_on_value(asked: &Asked<'_>, item: &Item) -> bool {
    let signature = asked.signature(item.id);
    let Some(SignatureKind::Function(function)) = signature.map(|it| &it.kind) else {
        return false;
    };
    let types = signature.map(|it| &it.types);
    let mut ty = function.parameters.first().map(|first| first.ty);
    while let (Some(types), Some(at)) = (types, ty) {
        let owner = match &types[at].content {
            TypeRef::Named(item, _) => Owner::Named(*item),
            TypeRef::Primitive(primitive) => Owner::Primitive(*primitive),
            TypeRef::Array(_) => Owner::Array,
            TypeRef::WithModes(_, inner) | TypeRef::Own(inner) => {
                ty = Some(*inner);
                continue;
            }
            TypeRef::Error(_)
            | TypeRef::Param(_)
            | TypeRef::Associated(..)
            | TypeRef::Chosen(..)
            | TypeRef::Tuple(_)
            | TypeRef::Function(_)
            | TypeRef::Row(_) => return false,
        };
        let homes = homes(asked, owner);
        let mut places = asked.kept.modules.homes(item.id);
        return places.any(|place| homes.contains(&place));
    }
    false
}

fn all_implemented(asked: &Asked<'_>, owner: Owner) -> Vec<ItemId> {
    let mut traits = Vec::new();
    for (_, signature) in asked.signatures() {
        let SignatureKind::Impl(Implementation {
            of: Ok(of), target, ..
        }) = &signature.kind
        else {
            continue;
        };
        let is_for_type = !matches!(signature.types[*target].content, TypeRef::Param(_));
        if is_for_type && is_for(signature, *target, owner) && !traits.contains(of) {
            traits.push(*of);
        }
    }
    traits
}

/// The functions of a trait, and those beside it: those that take `self` for a value, or all of them
/// for a type.
fn trait_functions(asked: &Asked<'_>, of: ItemId, form: Form) -> Vec<Candidate> {
    let Some(SignatureKind::Trait(declared)) = asked.signature(of).map(|it| &it.kind) else {
        return Vec::new();
    };
    let members = declared.members.iter().filter(|member| {
        let signature = asked.signature(member.item).map(|it| &it.kind);
        let Some(SignatureKind::Function(function)) = signature else {
            return false;
        };
        let first = function.parameters.first();
        let takes_self = first.is_some_and(|first| asked.text_of(first.name) == "self");
        // One whose name begins with `_` is only for the module of the trait.
        let is_for_others = !asked.text_of(member.name).starts_with('_');
        (form == Form::Type || takes_self) && (is_for_others || of.file == asked.from)
    });
    let candidates = members.filter_map(|member| {
        let mut candidate = asked.candidate(member.item, None, CandidateKind::Function)?;
        // The function is named after its trait, as in `Eq.eq`.
        candidate.label = asked.text_of(member.name);
        Some(candidate)
    });
    candidates.chain(beside(asked, of)).collect()
}

/// The functions beside a trait, whose first parameter is a value of any type with it (TYP-83).
fn beside(asked: &Asked<'_>, of: ItemId) -> Vec<Candidate> {
    let functions = asked.given_by(of.file).into_iter().filter(|item| {
        let signature = asked.signature(item.id);
        signature.is_some_and(|signature| is_beside(signature, of))
    });
    let candidates = functions.map(|item| asked.candidate(item.id, None, CandidateKind::Function));
    candidates.flatten().collect()
}

fn is_beside(signature: &Signature, of: ItemId) -> bool {
    let SignatureKind::Function(function) = &signature.kind else {
        return false;
    };
    let Some(first) = function.parameters.first() else {
        return false;
    };
    let mut ty = first.ty;
    while let TypeRef::WithModes(_, inner) = signature.types[ty].content {
        ty = inner;
    }
    let TypeRef::Param(parameter) = signature.types[ty].content else {
        return false;
    };
    let generic = signature.generics.get(parameter.position());
    let mut bounds = generic.iter().flat_map(|generic| &generic.bounds);
    bounds.any(|bound| bound.of == Ok(of))
}
