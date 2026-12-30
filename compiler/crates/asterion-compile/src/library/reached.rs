//! Which modules of the standard library a program needs.

use std::collections::{BTreeMap, BTreeSet};

use asterion_spec::library::paths;
use asterion_spec::{between, deriving};

use super::{files, indexes};

/// The module whose names every other one knows.
const PRELUDE: &str = "prelude";

/// The modules that files with these texts can reach. It looks at the lines that begin with
/// `import`, so it can name a module too many, for example from a comment. With a module too few, a
/// right program would have an error, so [`deriving::DERIVED`] has every trait that needs one, and a
/// name for several traits needs what they do. A module whose names an index passes on brings that
/// index along, which has the other functions of its types. Two modules that have a module between
/// them bring that one.
pub(crate) fn reached<'text>(texts: impl Iterator<Item = &'text str>) -> BTreeSet<&'static str> {
    let all: BTreeMap<&str, (&'static str, &str)> = files::library()
        .map(|(module, text)| (module, (module, text)))
        .collect();
    let indexes = indexes::of_modules(all.values().copied());
    // Any other name for several traits is imported, and its module imports what it stands for.
    let homes = all.values().filter(|(module, _)| is_for_deriving(module));
    let several: Vec<_> = homes.flat_map(|(_, text)| trait_names(text)).collect();
    // `[1, 2]` can be a list without an import.
    let mut left: Vec<&str> = vec![PRELUDE, paths::LIST];
    for text in texts {
        left.extend(imports(text));
        left.extend(derived_in(text, &several));
    }
    let mut reached = BTreeSet::new();
    while let Some(module) = left.pop() {
        if let Some((module, text)) = all.get(module)
            && reached.insert(*module)
        {
            left.extend(imports(text));
            left.extend(derived(text, &several));
            left.extend(indexes.get(*module).into_iter().flatten());
            let between = between::BETWEEN.iter();
            let between = between.filter(|known| known.of.iter().all(|one| reached.contains(one)));
            left.extend(between.map(|known| known.module));
        }
    }
    reached
}

/// The modules of the names after `deriving` in a module of the library, whose comments have such
/// names too.
fn derived(text: &str, several: &[TraitName<'_>]) -> Vec<&'static str> {
    let clauses = text.split("deriving (").skip(1);
    let clauses = clauses.map(|after| after.split("\n\n").next().unwrap_or(after));
    clauses
        .flat_map(|names| derived_in(names, several))
        .collect()
}

/// The modules that the names in `text` need after `deriving`.
fn derived_in(text: &str, several: &[TraitName<'_>]) -> Vec<&'static str> {
    let several = several.iter().filter(|one| text.contains(one.name));
    let texts = several.map(|one| one.parts).chain([text]);
    let known = texts.flat_map(|text| {
        let known = deriving::DERIVED.iter();
        known.filter(move |known| text.contains(known.name))
    });
    known.map(|known| known.module).collect()
}

/// Whether a module has a trait that needs no import after `deriving`, or is behind the index of one.
fn is_for_deriving(module: &str) -> bool {
    deriving::DERIVED.iter().any(|known| {
        let rest = module.strip_prefix(known.module);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

/// A name for several traits in the library.
struct TraitName<'text> {
    name: &'text str,
    /// The text after its `=`.
    parts: &'text str,
}

/// The names for several traits in a module, found by the lines of its text (TYP-101).
fn trait_names(text: &str) -> impl Iterator<Item = TraitName<'_>> {
    let traits = text.split("\npub").skip(1).filter_map(|rest| {
        let rest = rest.strip_prefix("(pkg)").unwrap_or(rest);
        rest.strip_prefix(" trait ")?.lines().next()
    });
    traits.filter_map(|line| {
        let (name, parts) = line.split_once(" = ")?;
        let is_name = name.chars().all(char::is_alphanumeric);
        is_name.then_some(TraitName { name, parts })
    })
}

/// The paths after `import` at the start of a line, also after `pub` or `pub(pkg)`.
fn imports(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| {
        let mut words = line
            .split_whitespace()
            .skip_while(|word| word.starts_with("pub"));
        (words.next() == Some("import")).then(|| words.next())?
    })
}
