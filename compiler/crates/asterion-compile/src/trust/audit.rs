//! Which system effects the packages of a program can use, and which of them have foreign code.

use std::collections::{BTreeMap, BTreeSet};

use asterion_check::Context;
use asterion_resolve::{ItemKind, Modules, PackageId, Signature, SignatureKind, Visibility};
use asterion_span::{ItemId, UnorderedMap};

use crate::project::Project;
use crate::project::checking::FindChecked;
use crate::surface::shapes;
use crate::trust::given::Given;

/// What a dependency of a program can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Audited {
    /// The name of the package.
    pub name: String,
    /// The system effects that its public functions, values, and implementations give, sorted.
    pub effects: Vec<String>,
    /// Whether it contains `extern` declarations, which can do what no effect shows.
    pub has_foreign_code: bool,
}

/// What the packages of a program can do.
pub(crate) struct Audit {
    /// The system effects that the public functions of the program itself give.
    pub(crate) own: BTreeSet<String>,
    /// The dependencies.
    pub(crate) packages: Vec<Audited>,
    /// The public functions, values, and implementations of the program itself, in the order of the
    /// declarations.
    pub(crate) public: Vec<ItemId>,
    /// The system effects that each function, value, and implementation of a dependency gives,
    /// sorted. Those that give none are left out.
    pub(crate) given: UnorderedMap<ItemId, Vec<String>>,
}

/// Looks at every package of the program except the standard library, in the order of the packages.
pub(crate) fn audit<'program>(
    project: &Project<'_>,
    modules: &Modules,
    context: &Context<'program>,
    declarations: impl Iterator<Item = (ItemId, &'program Signature)>,
) -> Audit {
    let mut effects: BTreeMap<PackageId, BTreeSet<String>> = BTreeMap::new();
    let mut foreign: BTreeSet<PackageId> = BTreeSet::new();
    let mut public = Vec::new();
    let mut given_by = UnorderedMap::default();
    let declarations: Vec<_> = declarations.collect();
    let written = declarations.iter().map(|(_, signature)| *signature);
    let written = written.filter(|signature| is_written(signature)).collect();
    let mut given = Given::new(project, context, written);
    for (id, signature) in declarations {
        let package = modules.package_of(id.file);
        // Nobody asks what the standard library uses, and it is most of the declarations.
        if package == PackageId::LIBRARY {
            continue;
        }
        let Some(item) = project.item(id) else {
            continue;
        };
        if let ItemKind::ExternFunction(_) = item.kind {
            foreign.insert(package);
        }
        let is_public = can_be_reached(signature) && is_public(project, context, id, signature);
        if is_public && package == PackageId::PROGRAM && !modules.is_test_file(id.file) {
            public.push(id);
        }
        // What only the program itself uses is its own matter.
        if !is_public && package == PackageId::PROGRAM {
            continue;
        }
        let found = given.by(signature);
        if found.is_empty() {
            continue;
        }
        if package != PackageId::PROGRAM {
            given_by.insert(id, found.iter().cloned().collect());
        }
        if is_public {
            effects.entry(package).or_default().extend(found);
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
        packages: audited.collect(),
        public,
        given: given_by,
    }
}

/// Whether the declaration has code or a value that a program can reach.
fn can_be_reached(signature: &Signature) -> bool {
    matches!(
        signature.kind,
        SignatureKind::Function(_) | SignatureKind::Const(_) | SignatureKind::Impl(_)
    )
}

/// Whether other packages can see the signature of this declaration. That includes functions of
/// public implementations and traits, which have no visibility of their own.
fn is_public(
    project: &Project<'_>,
    context: &Context<'_>,
    id: ItemId,
    signature: &Signature,
) -> bool {
    let Some(item) = project.item(id) else {
        return false;
    };
    if item.audience(context.names.program.modules) == Visibility::Public {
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
    if matches!(&owner.kind, ItemKind::Trait) {
        return owner.audience(context.names.program.modules) == Visibility::Public
            && has_code_in_trait(context, enclosing.item, id);
    }
    matches!(&owner.kind, ItemKind::Impl)
        && implementation_is_public(project, context, enclosing.item)
}

/// Whether a function of a trait has code, which implementations without one of their own run.
fn has_code_in_trait(context: &Context<'_>, declared: ItemId, function: ItemId) -> bool {
    let signature = (context.signatures)(declared);
    let Some(SignatureKind::Trait(declared)) = signature.map(|signature| &signature.kind) else {
        return false;
    };
    let mut members = declared.members.iter();
    members.any(|member| member.item == function && member.has_body)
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
            .is_some_and(|item| item.audience(context.names.program.modules) == Visibility::Public)
    };
    let trait_is_public = is_public(of);
    let alias_of = |item| shapes::alias_of(context.signatures, item);
    // As when packages are compared: an alias is the type that it stands for.
    let mut signature = signature.clone();
    let target = shapes::expand(&mut signature, implementation.target, &alias_of);
    trait_is_public && shapes::nameable_type(&signature, target, &is_public, &alias_of)
}

/// Whether the signature is that of an implementation that someone wrote.
fn is_written(signature: &Signature) -> bool {
    matches!(&signature.kind, SignatureKind::Impl(implementation) if implementation.inside.is_none())
}

/// The system effects in the row of `main`, sorted. They are everything that the program can do to
/// the outside world (PRG-03).
pub(crate) fn of_main(
    project: &Project<'_>,
    context: &Context<'_>,
    checked: &FindChecked<'_>,
    main: ItemId,
) -> Vec<String> {
    let Some(signature) = (context.signatures)(main) else {
        return Vec::new();
    };
    let found = asterion_check::system_effects_of_main(signature, checked(main), context);
    let names: BTreeSet<String> = found
        .iter()
        .map(|effect| project.text(effect.name))
        .collect();
    names.into_iter().collect()
}
