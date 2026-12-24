//! Names of the library that are there twice.

use std::collections::{BTreeMap, BTreeSet};

use asterion_syntax::ast::{Fn, Item, MemberList};

use crate::library::Finding;
use crate::library::modules::Module;

pub(super) fn findings(modules: &[Module]) -> Vec<Finding> {
    let mut found = types(modules);
    found.extend(last_words(modules));
    found.extend(failures(modules));
    found.extend(modules.iter().flat_map(operations));
    found
}

/// A type, effect, or trait whose name another module has too: a program would need `as` for both.
fn types(modules: &[Module]) -> Vec<Finding> {
    let mut homes: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for module in modules {
        for name in module.types() {
            homes.entry(name).or_default().insert(&module.path);
        }
    }
    homes.retain(|_, homes| homes.len() > 1);
    let found = homes.iter().flat_map(|(name, homes)| {
        // One line for each, so that the others stay as they are if one goes.
        let lines = homes.iter();
        lines.map(move |home| format!("{home}.{name}: another module has a type of this name"))
    });
    found.collect()
}

/// What a module beside a part of the library is called that shows what this part does (PRG-174). It has
/// the same word everywhere on purpose, because it does the same for another subject. A program that needs
/// two of them gives one another name with `as`.
const SHOWS_A_PART: &str = "observed";

/// Two modules whose functions code calls with the same word before them.
fn last_words(modules: &[Module]) -> Vec<Finding> {
    let mut known: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let imported = modules.iter().filter(|module| module.is_for_all());
    let compared = imported.filter(|module| module.last_word() != SHOWS_A_PART);
    for module in compared {
        known
            .entry(module.last_word())
            .or_default()
            .push(module.name());
    }
    known.retain(|_, modules| modules.len() > 1);
    let found = known.into_values().flatten();
    found
        .map(|name| format!("{name}: another module ends with the same word"))
        .collect()
}

/// A subject has one type of failure.
fn failures(modules: &[Module]) -> Vec<Finding> {
    let mut of: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for module in modules {
        let failures = module.types().filter(|name| name.ends_with("Error"));
        of.entry(module.subject()).or_default().extend(failures);
    }
    of.retain(|_, failures| failures.len() > 1);
    let found = of.into_iter().map(|(subject, failures)| {
        let failures: Vec<_> = failures.into_iter().collect();
        let failures = failures.join(", ");
        format!("{subject}: it has more than one type of failure: {failures}")
    });
    found.collect()
}

/// An operation with the name of a function of the same module: a program that calls the operation
/// skips what the function checks.
fn operations(module: &Module) -> Vec<Finding> {
    let functions = module.functions().filter_map(Fn::name);
    let functions: BTreeSet<_> = functions.map(|name| name.text().to_owned()).collect();
    let mut found = Vec::new();
    for item in &module.items {
        let Item::Effect(effect) = item else {
            continue;
        };
        if !module.is_open(effect.visibility().as_ref(), effect.name().as_ref()) {
            continue;
        }
        let operations = effect.members();
        let operations = operations.iter().flat_map(MemberList::functions);
        let operations = operations.filter_map(|operation| operation.name());
        for operation in operations {
            if let Some(effect) = effect.name()
                && functions.contains(operation.text())
            {
                let place = format!("{}.{effect}.{operation}", module.path);
                found.push(format!(
                    "{place}: a function has the name of this operation"
                ));
            }
        }
    }
    found
}
