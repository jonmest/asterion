//! What the dependencies of a program can do (PKG-11, PKG-12).

use std::collections::{BTreeMap, BTreeSet};

use asterion_check::Context;
use asterion_resolve::{ItemKind, Modules, PackageId, Signature, SignatureKind, Visibility};
use asterion_span::ItemId;

use crate::project::Project;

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
        let SignatureKind::Function(function) = &signature.kind else {
            continue;
        };
        if item.visibility != Visibility::Public {
            continue;
        }
        let used = function.effects.effects.iter();
        let used = used.filter(|effect| context.is_system_effect(effect.effect));
        let names = used.map(|effect| project.text(effect.effect.name));
        effects.entry(package).or_default().extend(names);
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

/// What the packages of a program can do.
pub(crate) struct Audit {
    /// The system effects that the public functions of the program itself use.
    pub(crate) own: BTreeSet<String>,
    /// Its dependencies.
    pub(crate) audit: Vec<Audited>,
}
