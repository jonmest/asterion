//! Checks the standard library against the principles that its code shows (decision 0074).
//!
//! What breaks one today is in the list `stdlib/not_yet.txt`, one line each. A new line is a mistake,
//! and so is one that is right by now, so the list only gets shorter. Its length is in `ratchet.toml`.

mod mentioned;
mod modules;
mod names;
mod shape;
mod signatures;

use std::collections::BTreeSet;
use std::io::Write;

use crate::Result;
use crate::files::Repository;
use crate::library::modules::Module;

pub(crate) use mentioned::check as check_sentences;

/// What breaks a principle today.
const NOT_YET: &str = "stdlib/not_yet.txt";

const HEADER: &str = "\
# What in the standard library breaks a principle and is not repaired yet, checked by
# `cargo xtask library`. No line may be added: `cargo xtask library --shorten` takes out what is right by now.
";

/// The folders of the library in their order. A module only needs those that come before its own.
const FOLDERS: [&str; 13] = [
    "core", "time", "text", "async", "encoding", "system", "crypto", "observe", "net", "database",
    "web", "cloud", "testing",
];

/// Something that breaks a principle: where, and which one.
type Finding = String;

/// Prints everything that breaks a principle, and with `--shorten` takes out of the list what is
/// right by now.
pub(crate) fn run(
    repository: &Repository,
    arguments: &[String],
    out: &mut impl Write,
) -> Result<bool> {
    let found = find(repository)?;
    if arguments.iter().any(|argument| argument == "--shorten") {
        let old = listed(repository)?;
        let left: BTreeSet<_> = old.intersection(&found).cloned().collect();
        write_list(repository, &left)?;
        writeln!(out, "{} of {} lines are left", left.len(), old.len())?;
    }
    for finding in &found {
        writeln!(out, "{finding}")?;
    }
    let problems = check(repository)?;
    writeln!(
        out,
        "\n{} in all, of which {} are new",
        found.len(),
        problems.len()
    )?;
    Ok(problems.is_empty())
}

/// Reports what is not in the list, and lines of the list that are right by now.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    Ok(compare(&listed(repository)?, &find(repository)?))
}

fn compare(listed: &BTreeSet<Finding>, found: &BTreeSet<Finding>) -> Vec<String> {
    let new = found.difference(listed).cloned();
    let right = listed.difference(found);
    let right = right.map(|line| {
        format!("{NOT_YET}: this is right by now, run `cargo xtask library --shorten`: {line}")
    });
    new.chain(right).collect()
}

/// How many lines the list has.
pub(crate) fn count(repository: &Repository) -> Result<usize> {
    Ok(listed(repository)?.len())
}

fn listed(repository: &Repository) -> Result<BTreeSet<Finding>> {
    let text = repository.read(NOT_YET)?;
    let lines = text.lines().map(str::trim);
    let lines = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    Ok(lines.map(str::to_owned).collect())
}

fn write_list(repository: &Repository, lines: &BTreeSet<Finding>) -> Result<()> {
    let mut text = HEADER.to_owned();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    repository.write(NOT_YET, &text)
}

fn find(repository: &Repository) -> Result<BTreeSet<Finding>> {
    Ok(all(&modules::read(repository)?))
}

fn all(modules: &[Module]) -> BTreeSet<Finding> {
    let mut found = BTreeSet::new();
    found.extend(shape::findings(modules));
    found.extend(names::findings(modules));
    for module in modules {
        found.extend(signatures::findings(module));
    }
    found
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::modules::{self, Module};
    use super::{all, compare};

    /// What is wrong with modules that are given with their paths.
    fn found(modules: &[(&str, &str)]) -> Vec<String> {
        let modules = modules.iter().map(|(path, text)| Module::of(path, text));
        all(&modules::with_parts(modules.collect()))
            .into_iter()
            .collect()
    }

    #[test]
    fn what_an_index_passes_on_is_checked_in_its_parts() {
        let index = format!(
            "{EXAMPLE}pub import std/net/pool/inner/size with Pool, PoolOptions, try_open\n\
             pub import std/net/pool/inner/more with MoreError, PoolError\n"
        );
        let size = "pub(pkg) import std/net/pool/inner/deep with try_open\n\
                    pub(pkg) type Pool = { size: i32 }\npub(pkg) type PoolOptions = { size: i32 }\n";
        let more = "pub(pkg) type PoolError = | Full\npub(pkg) type MoreError = | More\n\
                    pub(pkg) type Inside = i32\n";
        let other = format!("{EXAMPLE}pub type Pool = {{ size: i32 }}\npub type Inside = i32\n");
        assert_eq!(
            found(&[
                ("std/net/pool/lib", &index),
                ("std/net/pool/inner/size", size),
                ("std/net/pool/inner/more", more),
                (
                    "std/net/pool/inner/deep",
                    "pub(pkg) fn try_open() -> i32 { 1 }\n"
                ),
                ("std/web/other", &other),
            ]),
            [
                "std/net/pool/inner/deep.try_open: a `try_` gives an `Option`",
                "std/net/pool/inner/size.Pool: another module has a type of this name",
                "std/net/pool/inner/size.PoolOptions: a setting is a parameter with a default value",
                "std/net/pool: it has more than one type of failure: MoreError, PoolError",
                "std/web/other.Pool: another module has a type of this name",
            ]
        );
    }

    const EXAMPLE: &str = "/// About it.\n///\n/// ```ml\n/// use_it()\n/// ```\n\n";

    #[test]
    fn a_module_that_keeps_all_principles_has_no_findings() {
        let inner = "import std/core/list with List\n\
                     pub(pkg) type UrlError = | Empty deriving (Debug)\n\
                     pub(pkg) fn parse(text: String, strict: Bool = false) -> String \
                     does Fail[UrlError] { text }\n";
        let index = format!("{EXAMPLE}pub import std/net/urls/inner/read with UrlError, parse\n");
        let all = [
            ("std/net/urls/inner/read", inner),
            ("std/net/urls/lib", &index),
        ];
        assert_eq!(found(&all), Vec::<String>::new());
    }

    #[test]
    fn the_shape_of_a_module() {
        let long = format!("{EXAMPLE}{}", "let one: i32 = 1\n".repeat(500));
        assert_eq!(
            found(&[
                ("std/core/long", &long),
                ("std/csv", &format!("{EXAMPLE}let one: i32 = 1\n")),
                (
                    "std/net/lib",
                    &format!("{EXAMPLE}pub fn ask() -> Unit {{ () }}\n")
                ),
                (
                    "std/time/bare",
                    "import std/net/http with Request\npub fn go() -> Unit { () }\n"
                ),
            ]),
            [
                "std/core/long: the file has more than 500 lines",
                "std/csv: it is in none of the folders of the library",
                "std/net/lib: a `lib.ast` only passes on",
                "std/time/bare: it begins without an example",
                "std/time/bare: it needs `std/net/http`, whose folder comes later",
            ]
        );
    }

    #[test]
    fn names_that_are_there_twice() {
        let one = format!("{EXAMPLE}pub type Pool = {{ size: i32 }}\n");
        let two = format!(
            "{EXAMPLE}pub opaque type Pool = i32\npub(pkg) type Inside = i32\n\
             pub type OneError = | One\npub type TwoError = | Two\n\
             pub effect Rows {{\n  fn read() -> i32\n}}\npub fn read() -> i32 {{ 1 }}\n"
        );
        assert_eq!(
            found(&[("std/database/rows", &two), ("std/system/rows", &one),]),
            [
                "std/database/rows.Pool: another module has a type of this name",
                "std/database/rows.Rows.read: a function has the name of this operation",
                "std/database/rows: another module ends with the same word",
                "std/database/rows: it has more than one type of failure: OneError, TwoError",
                "std/system/rows.Pool: another module has a type of this name",
                "std/system/rows: another module ends with the same word",
            ]
        );
    }

    #[test]
    fn modules_that_show_a_part_have_the_same_word() {
        let modules = [
            ("std/database/observed", EXAMPLE),
            ("std/net/http/observed", EXAMPLE),
        ];
        assert_eq!(found(&modules), [""; 0]);
    }

    #[test]
    fn what_signatures_show() {
        let text = format!(
            "{EXAMPLE}pub type Options = {{ size: i32 }}\n\
             pub fn options() -> Options {{ Options {{ size: 1 }} }}\n\
             pub fn try_read(text: String) -> i32 {{ 1 }}\n\
             pub fn parse_all(text: String) -> Option[i32] {{ None }}\n\
             pub fn rows(at: String) -> Stream[i32] does Fail[String] {{ nothing() }}\n\
             pub fn wait_for(timeout: Duration = short) -> Unit {{ () }}\n\
             pub fn with_all(names: String, body: fn() -> Unit) -> Unit {{ body() }}\n"
        );
        assert_eq!(
            found(&[("std/system/names", &text)]),
            [
                "std/system/names.Options: a setting is a parameter with a default value",
                "std/system/names.options: a setting is a parameter with a default value",
                "std/system/names.parse_all: a `parse` says why it fails",
                "std/system/names.rows: the first element of a `Stream` tells what went wrong",
                "std/system/names.try_read: a `try_` gives an `Option`",
                "std/system/names.wait_for: `timeout` is a new word for a length of time",
                "std/system/names.with_all: a parameter hides the module",
                "std/system/names.with_all: what runs a block has no `with_` in its name",
            ]
        );
    }

    #[test]
    fn a_stream_leaves_room_for_more_effects() {
        let text = format!(
            "{EXAMPLE}pub fn lines(path: String) -> Stream[String, (Files, Fail[Lost])] {{ made() }}\n\
             pub fn input() -> Stream[Array[u8], Console] {{ made() }}\n\
             pub fn rows[E](path: String) -> Stream[String, (Files, Fail[Lost], E)] {{ made() }}\n\
             pub fn all[T, E](from: Stream[T, E]) -> Stream[T, E] {{ from }}\n"
        );
        let what = "a `Stream` leaves room for more effects, with `E` at the end of its row";
        assert_eq!(
            found(&[("std/system/names", &text)]),
            ["input", "lines"].map(|name| format!("std/system/names.{name}: {what}"))
        );
    }

    #[test]
    fn the_list_only_gets_shorter() {
        let set = |lines: &[&str]| -> BTreeSet<String> {
            lines.iter().map(|line| (*line).to_owned()).collect()
        };
        let problems = compare(&set(&["a", "b"]), &set(&["b", "c"]));
        assert_eq!(
            problems,
            [
                "c",
                "stdlib/not_yet.txt: this is right by now, run `cargo xtask library --shorten`: a",
            ]
        );
    }
}
