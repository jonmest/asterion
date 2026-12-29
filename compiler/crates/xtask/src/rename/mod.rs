//! Reads and writes the files for `asterion-rename`, which writes programs anew after names of the
//! standard library changed.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

use asterion_rename::{Files, Part, Request};

use crate::Result;
use crate::files::{self, Repository};

const USAGE: &str = "\
Usage: cargo run -p xtask --features rename -- rename --table <file> --old <folder> --new <folder> [options] <folder>

  <folder>          the repository that changes
  --table <file>    the old and the new names, one line each, as in `stdlib/moved.txt`
  --old <folder>    the library that the programs are written for: `stdlib/src` of an earlier commit
  --new <folder>    the library that they get, which says what a function is written with
  --only <modules>  only the names of these old modules, as in `std/core/secret,std/core/set`
  --library         only the library in `stdlib/src`, which has the content of the old one
  --moved           also adds the lines to `stdlib/moved.txt`, for the messages of the compiler
  --dry             only says what would change
";

/// The table for the messages of the compiler (MOD-42).
const MOVED: &str = "stdlib/moved.txt";

#[derive(Default)]
struct Arguments {
    table: String,
    old: String,
    new: String,
    folder: String,
    only: BTreeSet<String>,
    options: BTreeSet<String>,
}

pub(crate) fn run(arguments: &[String], out: &mut impl Write) -> Result<()> {
    let Some(arguments) = read(arguments) else {
        return Err(USAGE.into());
    };
    let root = Path::new(&arguments.folder);
    let part = if arguments.options.contains("--library") {
        Part::Library
    } else {
        Part::Programs
    };
    let request = Request {
        table: files::text(Path::new(&arguments.table))?,
        only: arguments.only,
        old: texts(Path::new(&arguments.old))?,
        new: texts(Path::new(&arguments.new))?,
        files: texts(root)?,
        parts: BTreeSet::from([part]),
    };
    let renamed = asterion_rename::rename(&request)?;
    let is_dry = arguments.options.contains("--dry");
    for (path, text) in &renamed.files {
        writeln!(out, "changed: {path}")?;
        if !is_dry {
            files::write_file(&root.join(path), text)?;
        }
    }
    if arguments.options.contains("--moved") && !is_dry {
        let path = root.join(MOVED);
        files::write_file(&path, &moved(&request, &files::text(&path)?))?;
    }
    for line in &renamed.left {
        writeln!(out, "{line}")?;
    }
    writeln!(out, "{} files changed", renamed.files.len())?;
    Ok(())
}

fn read(arguments: &[String]) -> Option<Arguments> {
    let mut found = Arguments::default();
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--table" => found.table.clone_from(arguments.next()?),
            "--old" => found.old.clone_from(arguments.next()?),
            "--new" => found.new.clone_from(arguments.next()?),
            "--only" => {
                let modules = arguments.next()?.split(',');
                found.only.extend(modules.map(str::to_owned));
            }
            "--library" | "--moved" | "--dry" => {
                found.options.insert(argument.clone());
            }
            other if other.starts_with('-') => return None,
            _ => found.folder.clone_from(argument),
        }
    }
    let needed = [&found.table, &found.old, &found.new, &found.folder];
    let has_all = needed.iter().all(|needed| !needed.is_empty());
    has_all.then_some(found)
}

/// The files below a folder that hold code, by their paths in it.
fn texts(folder: &Path) -> Result<Files> {
    let folder = Repository::at(folder);
    let mut found = Files::new();
    let is_wanted = |name: &str| {
        let ending = name.rsplit('.').next().unwrap_or_default();
        name == "asterion.toml" || matches!(ending, "ast" | "md" | "rs" | "txt")
    };
    for file in folder.files_named(".", &is_wanted)? {
        let path = file.path.trim_start_matches("./");
        found.insert(path.to_owned(), file.text);
    }
    Ok(found)
}

/// The table for the messages, with the lines about names that a program can import.
fn moved(request: &Request, old: &str) -> String {
    let known: BTreeSet<&str> = old.lines().collect();
    let mut moved = old.to_owned();
    for line in request.table.lines() {
        let module = line.split('.').next().unwrap_or_default();
        // One line for all types of whole numbers.
        let is_whole = |only: &String| module == "std/INT" && only.ends_with("/i32");
        let is_wanted = request.only.is_empty()
            || request.only.contains(module)
            || request.only.iter().any(is_whole);
        if module.starts_with("std/") && is_wanted && !known.contains(line) {
            moved.push_str(line);
            moved.push('\n');
        }
    }
    moved
}
