//! What can follow a dot (EXP-39, EXP-40): the public names of a module, the operations of an
//! effect, the functions of a type, and the fields and functions of a value.

use asterion_resolve::{
    Before, BuiltIn, CalledOn, Definition, Head, Implementation, Item, ItemKind, OfType, Owner,
    SignatureKind, TypeDefinition,
};
use asterion_span::{FileId, ItemId, TextRange, TextSize};

use crate::project::completion::Asked;
use crate::project::editor::candidate::{Candidate, CandidateKind, Found};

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
        ItemKind::Trait | ItemKind::TraitAlias => Definition::Trait(item.id),
        ItemKind::Effect(_) | ItemKind::EffectAlias => Definition::Effect(item.id),
        // Every module knows the types that are built in, so nobody imports one.
        ItemKind::BuiltIn(_)
        | ItemKind::Function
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
        Definition::Type(item) => {
            let owner =
                asterion_resolve::owner_of(asked.item(item)?, &|item| asked.signature(item));
            owner.map_or_else(Vec::new, |owner| functions(asked, owner, CalledOn::Type))
        }
        Definition::Primitive(primitive) => {
            let owner = Owner::BuiltIn(BuiltIn::Primitive(primitive));
            functions(asked, owner, CalledOn::Type)
        }
        Definition::Array => functions(asked, Owner::BuiltIn(BuiltIn::Array), CalledOn::Type),
        Definition::Effect(item) => effect(asked, item),
        Definition::Trait(item) => trait_functions(asked, item, CalledOn::Type),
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
    for function in functions(asked, owner, CalledOn::Value) {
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
            ItemKind::Trait | ItemKind::TraitAlias => CandidateKind::Trait,
            ItemKind::Effect(_) | ItemKind::EffectAlias => CandidateKind::Effect,
            ItemKind::BuiltIn(_)
            | ItemKind::TraitFunction { .. }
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
    // `deriving` also writes types, and implementations that have no name to write after the dot.
    let written = asked.given_by(effect.file).into_iter();
    let written = written
        .filter(|item| matches!(item.kind, ItemKind::Function) && item.written_for == Some(effect));
    let written: Vec<ItemId> = written.map(|item| item.id).collect();
    let all = |item| asked.signature(item);
    let functions = asked.with_names(|names| {
        let functions = names.program.functions_beside(effect, asked.from);
        let functions = functions.into_iter().map(|item| item.id);
        functions.collect::<Vec<_>>()
    });
    let functions = functions.unwrap_or_default().into_iter().filter(|item| {
        let is_operation = operations.contains(&item.name);
        !is_operation && all(*item).is_some_and(|it| it.has_effect(effect, &all))
    });
    for item in written.into_iter().chain(functions) {
        let candidate = asked.candidate(item, None, CandidateKind::Function);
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

/// The functions that the module of a type has for it, and those of the traits that it implements and
/// that the file that asks can name.
fn functions(asked: &Asked<'_>, owner: Owner, called: CalledOn) -> Vec<Candidate> {
    let mut found = Found::default();
    let all = |item| asked.signature(item);
    let of_type = asked.with_names(|names| {
        let before = Before { owner, called };
        let found = names.program.functions_of_type(before, asked.from, &all);
        found.into_iter().map(|item| item.id).collect::<Vec<_>>()
    });
    for item in of_type.unwrap_or_default() {
        if let Some(candidate) = asked.candidate(item, None, CandidateKind::Function) {
            found.add(candidate);
        }
    }
    for implemented in implemented(asked, owner) {
        for function in trait_functions(asked, implemented, called) {
            found.add(function);
        }
    }
    found.all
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
    trait_functions(asked, of, CalledOn::Value)
}

/// Whether a function is found after a dot, because the module of its first argument has it for this type.
pub(crate) fn is_called_on_value(asked: &Asked<'_>, item: &Item) -> bool {
    let all = |item| asked.signature(item);
    let signature = asked.signature(item.id);
    let first = signature.and_then(|signature| signature.first(&all));
    let Some(Head::Of(owner)) = first else {
        return false;
    };
    let found = asked.with_names(|names| {
        let called = CalledOn::Value;
        let (before, program) = (Before { owner, called }, names.program);
        let found = program.function_of_type(before, item.id.name, asked.from, &all);
        matches!(found, OfType::Function(found) if found.id == item.id)
    });
    found.unwrap_or(false)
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
        let head = signature.head(*target, &|item| asked.signature(item));
        if head == Head::Of(owner) && !traits.contains(of) {
            traits.push(*of);
        }
    }
    traits
}

/// The functions of a trait: those that take `self` for a value, or all of them for a type.
fn trait_functions(asked: &Asked<'_>, of: ItemId, called: CalledOn) -> Vec<Candidate> {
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
        (called == CalledOn::Type || takes_self) && (is_for_others || of.file == asked.from)
    });
    let candidates = members.filter_map(|member| {
        let mut candidate = asked.candidate(member.item, None, CandidateKind::Function)?;
        // The function is named after its trait, as in `Eq.eq`.
        candidate.label = asked.text_of(member.name);
        Some(candidate)
    });
    candidates.collect()
}
