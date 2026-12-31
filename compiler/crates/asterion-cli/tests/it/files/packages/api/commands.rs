//! What `asterion api write` writes for the APIs of a package, and what `asterion api check` says about it.

use std::fs;
use std::path::{Path, PathBuf};

use crate::files::packages::helpers::{self, manifest};
use crate::program;

/// What a command said, and how it ended.
struct Said {
    code: Option<i32>,
    out: String,
    err: String,
}

fn asterion(arguments: &[&str], folder: &Path) -> Said {
    let mut arguments = arguments.to_vec();
    let place = folder.to_str().unwrap();
    arguments.push(place);
    let output = program::asterion(&arguments);
    let text = |bytes: Vec<u8>| {
        let text = String::from_utf8(bytes).unwrap();
        text.replace(place, "notes").replace("notes/./", "notes/")
    };
    Said {
        code: output.status.code(),
        out: text(output.stdout),
        err: text(output.stderr),
    }
}

/// A package `notes` with an API whose effect has `operations`, and the version `version`.
fn package(name: &str, operations: &str, version: &str) -> PathBuf {
    let folder = helpers::folder_with(name, &[("asterion.toml", &manifest("notes", &[]))]);
    write(&folder, operations, version);
    folder
}

fn write(folder: &Path, operations: &str, version: &str) {
    let text = format!(
        "import std/encoding (Codec)\nimport std/net/remote (Api, CallProblem)\n\n\
         pub(pkg) type Stats = {{ notes: usize }} deriving (Eq, Debug, Codec)\n\n\
         pub(pkg) effect Notes {{\n{operations}\n}}\n\n\
         pub(pkg) let api: Api = remote.api(\"/api/notes\", version: \"{version}\")\n"
    );
    fs::write(folder.join("src/notes.ast"), text).unwrap();
}

fn read(folder: &Path, file: &str) -> String {
    fs::read_to_string(folder.join(file)).unwrap()
}

const STATS: &str = "  fn stats() -> Stats does Fail[CallProblem]";
const BOTH: &str = "  fn stats() -> Stats does Fail[CallProblem]\n  fn count(of: String) -> i32 does Fail[CallProblem]";

/// The package of the documents: the effect, and what is made from it.
const STOCK: &str = include_str!("stock.ast");
const STOCK_REMOTE: &str = include_str!("stock_remote.ast");

// [PRG-20], [PRG-25]
#[test]
fn the_file_of_the_example_is_written_letter_for_letter() {
    let index = "pub import stock (Problem, Stock)\npub import stock_remote (answer, at)\n";
    let folder = helpers::folder_with(
        "api_stock",
        &[
            ("asterion.toml", &manifest("stock_api", &[])),
            ("src/stock.ast", STOCK),
            ("src/lib.ast", index),
        ],
    );
    // The package does not compile before, because its index passes on what is not there yet.
    let written = asterion(&["api", "write"], &folder);
    assert_eq!(
        (written.code, written.out.as_str(), written.err.as_str()),
        (
            Some(0),
            "wrote `notes/src/stock_remote.ast`\nwrote `api.lock`\n",
            ""
        )
    );
    assert_eq!(read(&folder, "src/stock_remote.ast"), STOCK_REMOTE);
    assert_eq!(asterion(&["fmt", "--check"], &folder).code, Some(0));
    assert_eq!(asterion(&["check"], &folder).code, Some(0));
    let again = asterion(&["api", "write"], &folder);
    assert_eq!(
        (again.code, again.out.as_str()),
        (Some(0), "nothing changed\n")
    );
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!(
        (checked.code, checked.out.as_str()),
        (Some(0), "the APIs are those in `api.lock`\n")
    );
}

// [PRG-25]
#[test]
fn an_index_without_what_is_made_is_told_the_line() {
    let folder = package("api_index", STATS, "1");
    fs::write(
        folder.join("src/lib.ast"),
        "pub import notes (Notes, Stats)\n",
    )
    .unwrap();
    let written = asterion(&["api", "write"], &folder);
    assert_eq!(
        (written.code, written.out.as_str()),
        (
            Some(0),
            "wrote `notes/src/notes_remote.ast`\n\
             add `pub import notes_remote (answer, at)` to `notes/src/lib.ast`, so that other packages can \
             use it\n\
             wrote `api.lock`\n"
        )
    );
}

// [PRG-25], [PRG-265], [PRG-26]
#[test]
fn an_api_is_written_and_compared() {
    let folder = package("api_written", STATS, "1");
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!(checked.code, Some(1));
    assert_eq!(
        checked.err,
        "`notes/src/notes_remote.ast` is not there\n`asterion api write` makes them again\n"
    );
    assert_eq!(asterion(&["api", "write"], &folder).code, Some(0));
    assert_eq!(
        read(&folder, "api.lock"),
        "# Written by `asterion api write`. `asterion api check` compares the APIs with it.\n\
         api notes.Notes at \"/api/notes\" version \"1\"\n  \
         call stats() -> notes.Stats\n  \
         type notes.Stats = { notes: usize }\n"
    );
    fs::remove_file(folder.join("api.lock")).unwrap();
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!(checked.code, Some(1));
    assert_eq!(
        checked.err,
        "there is no `api.lock` next to `asterion.toml`: `asterion api write` writes it\n"
    );
}

// [PRG-26]
#[test]
fn a_change_that_older_callers_can_use_is_said_and_written() {
    let folder = package("api_compatible", STATS, "1");
    assert_eq!(asterion(&["api", "write"], &folder).code, Some(0));
    write(&folder, BOTH, "1");
    // First the file, whose difference is an error for every other command too.
    assert_eq!(asterion(&["api", "check"], &folder).code, Some(1));
    let said = "`notes.Notes` differs from `api.lock`:\n  \
                  + call count(of: String) -> i32\n\
                an older caller can use these changes, so the version can stay\n\
                a newer caller cannot use these changes while a copy of the service is not updated \
                yet, so update the service before its callers:\n  \
                  - a newer caller can call `count`, which an older service does not have: `Refused`\n";
    let written = asterion(&["api", "write"], &folder);
    assert_eq!(written.code, Some(0), "{}", written.err);
    assert_eq!(
        written.out,
        format!("wrote `notes/src/notes_remote.ast`\n{said}wrote `api.lock`\n")
    );
    assert_eq!(asterion(&["api", "check"], &folder).code, Some(0));
}

// [PRG-26]
#[test]
fn a_parameter_that_an_older_service_does_not_hear_is_named() {
    let folder = package("api_unheard", BOTH, "1");
    assert_eq!(asterion(&["api", "write"], &folder).code, Some(0));
    write(
        &folder,
        &BOTH.replace("of: String", "of: String, year: Option[i32]"),
        "1",
    );
    let written = asterion(&["api", "write"], &folder);
    assert_eq!(written.code, Some(0), "{}", written.err);
    assert!(
        written.out.contains(
            "update the service before its callers:\n  \
             - an older service takes no notice of the parameter `year` of `count`, and nobody is told\n"
        ),
        "{}",
        written.out
    );
}

// [PRG-26]
#[test]
fn a_change_that_older_callers_cannot_use_needs_another_version() {
    let folder = package("api_breaking", BOTH, "1");
    assert_eq!(asterion(&["api", "write"], &folder).code, Some(0));
    let accepted = read(&folder, "api.lock");
    write(&folder, STATS, "1");
    let error = "error: an older caller cannot use these changes of `notes.Notes`, whose version \
                 is still \"1\":\n  \
                   - an older caller can call `count`, which the service does not have: \
                 `Refused`\n\
                 change the version in `api`, so that older callers get `OtherVersion` and load \
                 again (PRG-26)\n";
    // The code is written, so that the work can go on, and the API is not.
    let refused = asterion(&["api", "write"], &folder);
    assert_eq!((refused.code, refused.err.as_str()), (Some(1), error));
    assert!(!read(&folder, "src/notes_remote.ast").contains("count"));
    assert_eq!(read(&folder, "api.lock"), accepted);
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!((checked.code, checked.err.as_str()), (Some(1), error));
    assert_eq!(
        checked.out,
        "`notes.Notes` differs from `api.lock`:\n  - call count(of: String) -> i32\n"
    );
    write(&folder, STATS, "2");
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!((checked.code, checked.err.as_str()), (Some(1), ""));
    assert_eq!(
        checked.out,
        "`notes.Notes` differs from `api.lock`:\n  \
           - api notes.Notes at \"/api/notes\" version \"1\"\n  \
           - call count(of: String) -> i32\n  \
           + api notes.Notes at \"/api/notes\" version \"2\"\n\
         the version changed from \"1\" to \"2\", so an older caller gets `OtherVersion` and \
         loads again instead of meeting these changes:\n  \
           - an older caller can call `count`, which the service does not have: `Refused`\n\
         `asterion api write` writes them to `api.lock`\n"
    );
    assert_eq!(asterion(&["api", "write"], &folder).code, Some(0));
    assert_eq!(asterion(&["api", "check"], &folder).code, Some(0));
}

// [PRG-26]
#[test]
fn a_package_that_does_not_compile_gets_its_file_and_shows_why() {
    let folder = package("api_broken", STATS, "1");
    fs::write(
        folder.join("src/other.ast"),
        "pub(pkg) fn one() -> i32 { \"one\" }\n",
    )
    .unwrap();
    let written = asterion(&["api", "write"], &folder);
    assert_eq!(
        (written.code, written.out.as_str()),
        (Some(1), "wrote `notes/src/notes_remote.ast`\n")
    );
    assert!(written.err.contains("error[TYP-15]"), "{}", written.err);
    assert!(
        written.err.ends_with(
            "`api.lock` is not written because of these errors: run `asterion api write` again without \
             them\n"
        ),
        "{}",
        written.err
    );
    assert!(!folder.join("api.lock").exists());
}

// [PRG-25]
#[test]
fn a_file_of_a_person_stays_and_one_without_an_effect_goes() {
    let folder = package("api_files", STATS, "1");
    let own = "/// Mine.\npub(pkg) fn one() -> i32 { 1 }\n";
    fs::write(folder.join("src/notes_remote.ast"), own).unwrap();
    let refused = asterion(&["api", "write"], &folder);
    assert_eq!(
        (refused.code, refused.err.as_str()),
        (
            Some(1),
            "`notes/src/notes_remote.ast` would be made from an effect, but a person wrote it: give it \
             another name\n"
        )
    );
    assert_eq!(read(&folder, "src/notes_remote.ast"), own);

    fs::remove_file(folder.join("src/notes_remote.ast")).unwrap();
    assert_eq!(asterion(&["api", "write"], &folder).code, Some(0));
    fs::remove_file(folder.join("src/notes.ast")).unwrap();
    fs::remove_file(folder.join("api.lock")).unwrap();
    fs::write(folder.join("src/other.ast"), own).unwrap();
    let removed = asterion(&["api", "write"], &folder);
    assert_eq!(
        (removed.code, removed.out.as_str()),
        (Some(0), "removed `notes/src/notes_remote.ast`\n")
    );
}

// [PRG-26]
#[test]
fn there_is_nothing_to_write_without_an_api() {
    let folder = helpers::folder_with(
        "api_none",
        &[
            ("asterion.toml", &manifest("plain", &[])),
            ("src/lib.ast", "pub fn one() -> i32 { 1 }\n"),
        ],
    );
    let nothing = "no file of the package has a `let api: Api` beside an effect\n";
    let written = asterion(&["api", "write"], &folder);
    assert_eq!((written.code, written.err.as_str()), (Some(1), nothing));
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!((checked.code, checked.out.as_str()), (Some(0), nothing));
    assert!(!folder.join("api.lock").exists());
}

// [PRG-26]
#[test]
fn an_api_lock_that_cannot_be_read_is_an_error() {
    let folder = package("api_unreadable", STATS, "1");
    assert_eq!(asterion(&["api", "write"], &folder).code, Some(0));
    fs::write(
        folder.join("api.lock"),
        "api notes.Notes at \"/api/notes\" version \"1\"\n  call count(\n",
    )
    .unwrap();
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!(checked.code, Some(1));
    assert_eq!(
        checked.err,
        "`api.lock` cannot be read: line 2 does not have the form of the description. Remove it, \
         and `asterion api write` writes it anew\n"
    );
}

// [PRG-27]
#[test]
fn an_old_file_stops_every_command_and_a_change_without_a_version_warns() {
    let folder = package("api_warned", BOTH, "1");
    assert_eq!(asterion(&["api", "write"], &folder).code, Some(0));
    write(&folder, STATS, "1");
    for command in ["check", "build", "test"] {
        let stopped = asterion(&[command], &folder);
        assert_eq!(stopped.code, Some(1), "{command}");
        assert!(
            stopped.err.contains(
                "`notes_remote.ast` does not fit `notes.ast` any more: it still has `count`"
            ) && stopped.err.contains("help: run `asterion api write`"),
            "{}",
            stopped.err
        );
    }
    assert_eq!(asterion(&["api", "write"], &folder).code, Some(1));
    let warning = "warning: an older caller cannot use a change of `notes.Notes`, whose version is \
                   still \"1\" (PRG-27): an older caller can call `count`, which the service \
                   does not have: `Refused`\n";
    let tested = asterion(&["test"], &folder);
    assert_eq!(tested.code, Some(0), "{}", tested.err);
    assert!(tested.err.starts_with(warning), "{}", tested.err);
    let built = asterion(&["build"], &folder);
    assert!(built.err.starts_with(warning), "{}", built.err);
}
