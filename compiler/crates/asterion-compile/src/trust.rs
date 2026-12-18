//! What the dependencies of a program can do (PKG-11, PKG-12).

use std::collections::{BTreeMap, BTreeSet};

use asterion_check::Context;
use asterion_resolve::{
    ItemKind, Modules, PackageId, Row, Signature, SignatureKind, TypeRef, Visibility,
};
use asterion_span::ItemId;

use crate::project::Project;
use crate::shapes;

/// What a dependency of a program can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Audited {
    /// The name of the package.
    pub name: String,
    /// The system effects that its public functions use, sorted.
    pub effects: Vec<String>,
    /// Whether it contains `extern` declarations, which can do what no effect shows.
    pub has_foreign_code: bool,
}

/// Looks at every package of the program except the program itself and the standard library, in
/// the order of the packages.
pub(crate) fn audit<'program>(
    project: &Project<'_>,
    modules: &Modules,
    context: &Context<'_>,
    declarations: impl Iterator<Item = (ItemId, &'program Signature)>,
) -> Audit {
    let mut effects: BTreeMap<PackageId, BTreeSet<String>> = BTreeMap::new();
    let mut foreign = BTreeSet::new();
    for (id, signature) in declarations {
        let package = modules.package_of(id.file);
        let Some(item) = project.item(id) else {
            continue;
        };
        if let ItemKind::ExternFunction(_) = item.kind {
            foreign.insert(package);
        }
        if !is_public_signature(project, context, id, signature) {
            continue;
        }
        let mut used = BTreeSet::new();
        collect_effects(project, context, signature, &mut used);
        if !used.is_empty() {
            effects.entry(package).or_default().extend(used);
        }
    }
    let own = effects.remove(&PackageId::PROGRAM).unwrap_or_default();
    let packages = project.packages.iter();
    let dependencies = packages.filter(|link| link.package != PackageId::PROGRAM);
    let audited = dependencies.filter_map(|link| {
        let effects = effects.remove(&link.package).unwrap_or_default();
        Some(Audited {
            name: link.name.clone()?,
            effects: effects.into_iter().collect(),
            has_foreign_code: foreign.contains(&link.package),
        })
    });
    Audit {
        own,
        audit: audited.collect(),
    }
}

/// Whether other packages can see the signature of this declaration. That includes functions of
/// public implementations, which have no visibility of their own.
fn is_public_signature(
    project: &Project<'_>,
    context: &Context<'_>,
    id: ItemId,
    signature: &Signature,
) -> bool {
    let Some(item) = project.item(id) else {
        return false;
    };
    if item.visibility == Visibility::Public {
        return true;
    }
    if matches!(&item.kind, ItemKind::Impl) {
        return implementation_is_public(project, context, id);
    }
    let Some(enclosing) = signature.enclosing else {
        return false;
    };
    let Some(owner) = project.item(enclosing.item) else {
        return false;
    };
    matches!(&owner.kind, ItemKind::Impl)
        && implementation_is_public(project, context, enclosing.item)
}

/// Whether other packages can name both the trait and the type of an implementation.
fn implementation_is_public(project: &Project<'_>, context: &Context<'_>, id: ItemId) -> bool {
    let Some(signature) = (context.signatures)(id) else {
        return false;
    };
    let SignatureKind::Impl(implementation) = &signature.kind else {
        return false;
    };
    let Some(of) = implementation.of.ok() else {
        return false;
    };
    let is_public = |item: ItemId| {
        project
            .item(item)
            .is_some_and(|item| item.visibility == Visibility::Public)
    };
    let trait_is_public = is_public(of);
    let target_is_public = shapes::nameable_type(signature, implementation.target, &is_public);
    trait_is_public && target_is_public
}

/// Adds the system effects in every row of this signature, including rows inside its types.
fn collect_effects(
    project: &Project<'_>,
    context: &Context<'_>,
    signature: &Signature,
    effects: &mut BTreeSet<String>,
) {
    for (_, located) in signature.types.iter() {
        match &located.content {
            TypeRef::Function(function) => {
                add_row_effects(project, context, &function.effects, effects);
            }
            TypeRef::Row(row) => add_row_effects(project, context, row, effects),
            TypeRef::Error(_)
            | TypeRef::Primitive(_)
            | TypeRef::Array(_)
            | TypeRef::Named(..)
            | TypeRef::Param(_)
            | TypeRef::Associated(..)
            | TypeRef::Own(_)
            | TypeRef::Chosen(..)
            | TypeRef::Tuple(_)
            | TypeRef::WithModes(..) => {}
        }
    }
    match &signature.kind {
        SignatureKind::Function(function) => {
            add_row_effects(project, context, &function.effects, effects);
        }
        SignatureKind::Effect(operations) => {
            for operation in operations {
                add_row_effects(project, context, &operation.function.effects, effects);
            }
        }
        SignatureKind::Type(..)
        | SignatureKind::Const(_)
        | SignatureKind::Test
        | SignatureKind::Trait(_)
        | SignatureKind::Impl(_)
        | SignatureKind::Unsupported => {}
    }
}

fn add_row_effects(
    project: &Project<'_>,
    context: &Context<'_>,
    row: &Row,
    effects: &mut BTreeSet<String>,
) {
    let used = row
        .effects
        .iter()
        .filter(|effect| context.is_system_effect(effect.effect));
    effects.extend(used.map(|effect| project.text(effect.effect.name)));
}

/// The system effects in the row of `main`, sorted. They are everything that the program can do to
/// the outside world (PRG-03).
pub(crate) fn of_main(project: &Project<'_>, context: &Context<'_>, main: ItemId) -> Vec<String> {
    let mut effects = BTreeSet::new();
    let signature = (context.signatures)(main);
    if let Some(SignatureKind::Function(function)) = signature.map(|signature| &signature.kind) {
        add_row_effects(project, context, &function.effects, &mut effects);
    }
    effects.into_iter().collect()
}

/// What the packages of a program can do.
pub(crate) struct Audit {
    /// The system effects that the public functions of the program itself use.
    pub(crate) own: BTreeSet<String>,
    /// Its dependencies.
    pub(crate) audit: Vec<Audited>,
}
