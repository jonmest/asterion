//! Which types of the library can stand where a value is read or written, and which are failures.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::files::folder;

/// The traits for one value in a format, on a command line, and in a database.
const PLACES: [&str; 5] = ["Encode", "Decode", "Arguments", "FromColumn", "ToSql"];

/// A type that lacks some of the traits, and why.
struct Hole {
    ty: &'static str,
    lacks: &'static [&'static str],
    why: &'static str,
}

const HOLES: [Hole; 8] = [
    Hole {
        ty: "ColumnValue",
        lacks: &["Encode", "Decode", "Arguments", "FromColumn"],
        why: "it is what a handler of a database gives, and a program reads into a type",
    },
    Hole {
        ty: "Key",
        lacks: &["Encode", "Arguments", "FromColumn", "ToSql"],
        why: "a service reads its secret from its settings, and `key.to_text()` writes one on purpose",
    },
    Hole {
        ty: "LogLevel",
        lacks: &["Arguments", "FromColumn", "ToSql"],
        why: "every program has a log, and the modules of the traits are for native programs or \
              large; `LogLevel.parse` reads the text of an option",
    },
    Hole {
        ty: "Query",
        lacks: &["Encode", "Decode", "Arguments", "FromColumn"],
        why: "a piece of SQL that comes from outside is what `sql` prevents",
    },
    Hole {
        ty: "Unit",
        lacks: &["Arguments", "FromColumn", "ToSql"],
        why: "it has no text",
    },
    Hole {
        ty: "Url",
        lacks: &["Arguments", "FromColumn", "ToSql"],
        why: "pages use it, and the modules of the traits are for native programs or large; a \
              record keeps the text, and `url.parse` reads it",
    },
    Hole {
        ty: "Number",
        lacks: &["Arguments", "FromColumn", "ToSql"],
        why: "it is a part of a `Value`, and a program reads into a type for numbers",
    },
    Hole {
        ty: "Value",
        lacks: &["Arguments"],
        why: "it is not one value but many",
    },
];

/// The text of every module of the library.
fn modules() -> Vec<String> {
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../stdlib/src")];
    let mut texts = Vec::new();
    while let Some(folder) = folders.pop() {
        let entries = fs::read_dir(folder).unwrap();
        let mut paths: Vec<PathBuf> = entries.map(|entry| entry.unwrap().path()).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                folders.push(path);
            } else {
                texts.push(String::from_utf8(folder::read(&path)).unwrap());
            }
        }
    }
    texts
}

/// The traits that the library implements for one type: `impl Encode for Date`, and `Encode` after
/// `deriving` of an opaque type. A type with type parameters depends on what is inside.
fn implemented() -> BTreeMap<String, BTreeSet<&'static str>> {
    let mut found: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new();
    for text in modules() {
        for line in text.lines() {
            let Some((name, ty)) = line
                .strip_prefix("impl ")
                .and_then(|rest| rest.split_once(" for "))
            else {
                continue;
            };
            let ty = ty.split(" {").next().unwrap_or(ty);
            if let Some(place) = PLACES.iter().find(|place| **place == name)
                && !ty.contains('[')
            {
                found.entry(ty.to_owned()).or_default().insert(place);
            }
        }
        for declared in text.split("\npub opaque type ").skip(1) {
            let ty = declared.split([' ', '[']).next().unwrap();
            let declared = declared.split("\n\n").next().unwrap();
            let Some((_, derived)) = declared.split_once("deriving (") else {
                continue;
            };
            let names: Vec<_> = derived.split([',', '(', ')', ' ', '\n']).collect();
            for place in PLACES.iter().filter(|place| names.contains(place)) {
                found.entry(ty.to_owned()).or_default().insert(place);
            }
        }
    }
    found
}

// [TYP-26], [PRG-28], [PRG-52]
#[test]
fn a_type_that_is_read_or_written_in_one_place_is_so_in_all() {
    let mut problems = Vec::new();
    let types = implemented();
    for (ty, has) in &types {
        let hole = HOLES.iter().find(|hole| hole.ty == ty);
        let (allowed, why) = hole.map_or((&[][..], ""), |hole| (hole.lacks, hole.why));
        for place in PLACES {
            match (has.contains(place), allowed.contains(&place)) {
                (false, false) => problems.push(format!(
                    "`{ty}` does not implement `{place}`: write it, or a reason in `HOLES`"
                )),
                (true, true) => problems.push(format!(
                    "`{ty}` implements `{place}`, although it has a reason not to: {why}"
                )),
                (true, false) | (false, true) => {}
            }
        }
    }
    for hole in HOLES {
        if !types.contains_key(hole.ty) {
            problems.push(format!("there is no type `{}`", hole.ty));
        }
    }
    assert!(types.len() > 20, "{types:?}");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// [TYP-26]
#[test]
fn each_type_that_json_has_is_written_and_read_back_by_a_test() {
    let test = include_str!(
        "../../../../../../../tests/conformance/types/TYP_26_written_and_read_back.ast"
    );
    let words: BTreeSet<&str> = test
        .split(|letter: char| !letter.is_alphanumeric())
        .collect();
    for (ty, has) in implemented() {
        let is_tested = ty == "Unit" || words.contains(ty.as_str());
        assert!(is_tested || !has.contains("Encode"), "`{ty}` is not in it");
    }
}

/// A program cannot write `impl CanRetry` for a type of the library, so without this one a block that can
/// fail in this way cannot be in `async.retry` or `kafka.consume`.
// [PRG-150]
#[test]
fn each_failure_of_the_library_says_whether_another_try_helps() {
    let texts = modules();
    let failures: BTreeSet<&str> = texts
        .iter()
        .flat_map(|text| text.lines())
        .filter_map(|line| {
            let declared = line
                .strip_prefix("pub type ")
                .or_else(|| line.strip_prefix("pub(pkg) type "))?;
            let name = declared.split([' ', '[']).next()?;
            name.ends_with("Error").then_some(name)
        })
        // Nobody sees this one outside of the client of Redis.
        .filter(|name| *name != "WireError")
        .collect();
    let lacks: Vec<_> = failures
        .iter()
        .filter(|name| {
            let line = format!("impl CanRetry for {name} {{");
            !texts.iter().any(|text| text.contains(&line))
        })
        .collect();
    assert!(failures.len() > 20, "{failures:?}");
    assert!(lacks.is_empty(), "without `CanRetry`: {lacks:?}");
}
