//! Which modules of the standard library a program needs.

use std::collections::{BTreeMap, BTreeSet};

use asterion_spec::library::paths;
use asterion_spec::{between, deriving};

use super::{files, indexes};

/// The module whose names every other one knows.
const PRELUDE: &str = "prelude";

/// The modules that files with these texts can reach. It looks at the lines that begin with
/// `import`, so it can name a module too many, for example from a comment. With a module too few, a
/// right program would have an error, so `deriving (Remote)`, whose code names modules that the file may not
/// import, brings [`deriving::FOR_REMOTE`]. A module whose names an index passes on brings that
/// index along, which has the other functions of its types. Two modules that have a module between
/// them bring that one.
pub(crate) fn reached<'text>(texts: impl Iterator<Item = &'text str>) -> BTreeSet<&'static str> {
    let all: BTreeMap<&str, (&'static str, &str)> = files::library()
        .map(|(module, text)| (module, (module, text)))
        .collect();
    let indexes = indexes::of_modules(all.values().copied());
    // `[1, 2]` can be a list without an import.
    let mut left: Vec<&str> = vec![PRELUDE, paths::LIST];
    for text in texts {
        left.extend(imports(text));
        if text.contains("Remote") {
            left.extend(deriving::FOR_REMOTE);
        }
    }
    let mut reached = BTreeSet::new();
    while let Some(module) = left.pop() {
        if let Some((module, text)) = all.get(module)
            && reached.insert(*module)
        {
            left.extend(imports(text));
            left.extend(indexes.get(*module).into_iter().flatten());
            let between = between::BETWEEN.iter();
            let between = between.filter(|known| known.of.iter().all(|one| reached.contains(one)));
            left.extend(between.map(|known| known.module));
        }
    }
    reached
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
