//! Which modules of the standard library a program needs.

use std::collections::{BTreeMap, BTreeSet};

use asterion_spec::{between, deriving, library};

use super::{files, indexes};

/// The module whose names every other one knows.
const PRELUDE: &str = "prelude";

/// The modules that files with these texts can reach. It looks at the lines that begin with
/// `import`, so it can name a module too many, for example from a comment. With a module too few, a
/// right program would have an error, so [`deriving::DERIVED`] has every name that needs one. A module whose
/// names an index passes on brings that index along, which has the other functions of its types.
/// Two modules that have a module between them bring that one.
pub(crate) fn reached<'text>(texts: impl Iterator<Item = &'text str>) -> BTreeSet<&'static str> {
    let all: BTreeMap<&str, (&'static str, &str)> = files::library()
        .map(|(module, text)| (module, (module, text)))
        .collect();
    let indexes = indexes::of_modules(all.values().copied());
    let mut left: Vec<&str> = vec![PRELUDE];
    left.extend(library::ALWAYS);
    for text in texts {
        left.extend(imports(text));
        let derived = deriving::DERIVED.iter();
        let derived = derived.filter(|known| text.contains(known.name));
        left.extend(derived.map(|known| known.module));
    }
    let mut reached = BTreeSet::new();
    while let Some(module) = left.pop() {
        if let Some((module, text)) = all.get(module)
            && reached.insert(*module)
        {
            left.extend(imports(text));
            for module in derived(text) {
                left.push(module);
            }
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
fn derived(text: &str) -> impl Iterator<Item = &'static str> + use<'_> {
    text.split("deriving (").skip(1).flat_map(|after| {
        let names = after.split("\n\n").next().unwrap_or(after);
        let known = deriving::DERIVED.iter();
        let known = known.filter(move |known| names.contains(known.name));
        known.map(|known| known.module)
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
