//! The modules that sentences name: in messages of the compiler, in comments, in documents, and in the
//! specification. No type and no test sees that one of them moved.

use std::collections::BTreeSet;

use crate::Result;
use crate::files::{Repository, TextFile};

/// Where people read such sentences, with the ending of the files.
const PLACES: [(&str, &str); 4] = [
    ("compiler/crates", "rs"),
    ("docs", "md"),
    ("design/spec", "md"),
    ("stdlib/src", "ast"),
];

/// What writes programs anew has the names of modules that are nowhere as its examples.
const LEFT_OUT: &str = "compiler/crates/asterion-rename/";

/// Before the tests in a file, which have libraries of their own.
const TESTS: &str = "#[cfg(test)]";

/// How the paths of the library begin.
const START: &str = "std/";

/// Reports each module of the library that is named and is not there.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let mut known = BTreeSet::new();
    for file in repository.files("stdlib/src", "ast")? {
        let path = file.path.trim_start_matches("stdlib/src/");
        add(
            &mut known,
            &format!("std/{}", path.trim_end_matches(".ast")),
        );
    }
    let mut problems = Vec::new();
    for (folder, ending) in PLACES {
        let mut files = repository.files(folder, ending)?;
        files.retain(|file| {
            let is_code = ending != "rs" || file.path.contains("/src/");
            is_code && !file.path.starts_with(LEFT_OUT)
        });
        problems.extend(files.iter().flat_map(|file| unknown(file, &known)));
    }
    Ok(problems)
}

/// Adds a module and the folders that it is in. The `lib.ast` of a folder has the name of the folder.
fn add(known: &mut BTreeSet<String>, module: &str) {
    let mut path = module;
    known.insert(path.to_owned());
    while let Some((folder, _)) = path.rsplit_once('/') {
        known.insert(folder.to_owned());
        path = folder;
    }
}

fn unknown(file: &TextFile, known: &BTreeSet<String>) -> Vec<String> {
    let text = file.text.split(TESTS).next().unwrap_or_default();
    let lines = text.lines().zip(1..);
    let found = lines.flat_map(|(line, number)| {
        let named = named(line).filter(|path| !known.contains(*path));
        // A message about a module that is not there names one.
        let named = named.filter(|path| !line.contains(&format!("no module `{path}`")));
        named.map(move |path| {
            let place = format!("{}:{number}", file.path);
            format!("{place}: the library has no module `{path}`")
        })
    });
    found.collect()
}

/// The paths of modules in a line, such as `std/net/http/route` in `std/net/http/route.get`.
fn named(line: &str) -> impl Iterator<Item = &str> {
    let is_word =
        |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_';
    let starts = line.match_indices(START).map(|(start, _)| start);
    let starts = starts.filter(move |start| {
        let before = line.get(..*start).and_then(|before| before.chars().last());
        !before.is_some_and(|before| before.is_alphanumeric() || "/.@-_".contains(before))
    });
    starts.filter_map(move |start| {
        let rest = line.get(start..)?;
        let end = rest.find(|letter| !is_word(letter) && letter != '/');
        let path = rest.get(..end.unwrap_or(rest.len()))?.trim_end_matches('/');
        path.contains('/').then_some(path)
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{add, unknown};
    use crate::files::TextFile;

    #[test]
    fn a_sentence_that_names_a_module_which_is_not_there_is_found() {
        let mut known = BTreeSet::new();
        add(&mut known, "std/net/http/route");
        add(&mut known, "std/core/stream/lib");
        let text = "// `std/net/http/route.get` and `std/core/stream`, std/net/http, and std/core/\n\
                    // see stdlib/std/none, @std/none, and there is no module `std/none`\n\
                    \"write `import std/clock with Time`\"\n\
                    #[cfg(test)]\n\"std/moon\"\n";
        let file = TextFile {
            path: "a.rs".to_owned(),
            text: text.to_owned(),
        };
        assert_eq!(
            unknown(&file, &known),
            ["a.rs:3: the library has no module `std/clock`"]
        );
    }
}
