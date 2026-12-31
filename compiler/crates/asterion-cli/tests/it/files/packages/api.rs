//! The description of the APIs of a package, and the accepted one in `api.lock`.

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
    arguments.push(folder.to_str().unwrap());
    let output = program::asterion(&arguments);
    Said {
        code: output.status.code(),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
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
        "import std/encoding (Codec)\nimport std/net/remote (Api)\n\n\
         pub type Stats = {{ notes: usize }} deriving (Eq, Debug, Codec)\n\n\
         pub effect Notes {{\n{operations}\n}} deriving (Remote)\n\n\
         pub fn api() -> Api {{ Api {{ path: \"/api/notes\", version: \"{version}\" }} }}\n"
    );
    fs::write(folder.join("src/lib.ast"), text).unwrap();
}

const STATS: &str = "  fn stats() -> Stats";
const BOTH: &str = "  fn stats() -> Stats\n  fn count() -> i32";

// [PRG-25], [PRG-26]
#[test]
fn the_accepted_api_is_written_and_compared() {
    let folder = package("api_accepted", STATS, "1");
    let described = asterion(&["api", "describe"], &folder);
    let description = "api lib.Notes at \"/api/notes\" version \"1\"\n  \
                       call stats() -> lib.Stats\n  \
                       type lib.Stats = { notes: usize }\n";
    assert_eq!(
        (described.code, described.out.as_str()),
        (Some(0), description)
    );
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!(checked.code, Some(1));
    assert_eq!(
        checked.err,
        "there is no `api.lock` next to `asterion.toml`: `asterion api accept` writes it\n"
    );
    let accepted = asterion(&["api", "accept"], &folder);
    assert_eq!(
        (accepted.code, accepted.out.as_str()),
        (Some(0), "wrote `api.lock`\n")
    );
    let lock = fs::read_to_string(folder.join("api.lock")).unwrap();
    assert_eq!(
        lock,
        format!(
            "# Written by `asterion api accept`. `asterion api check` compares the APIs with \
             it.\n{description}"
        )
    );
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!(
        (checked.code, checked.out.as_str()),
        (Some(0), "the APIs are the accepted ones in `api.lock`\n")
    );
}

// [PRG-26]
#[test]
fn a_change_that_older_callers_can_use_needs_to_be_accepted() {
    let folder = package("api_compatible", STATS, "1");
    assert_eq!(asterion(&["api", "accept"], &folder).code, Some(0));
    write(&folder, BOTH, "1");
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!(checked.code, Some(1));
    assert_eq!(checked.err, "");
    assert_eq!(
        checked.out,
        "`lib.Notes` differs from `api.lock`:\n  \
           + call count() -> i32\n\
         an older caller can use these changes, so the version can stay\n\
         a newer caller cannot use these changes while a copy of the service is not updated \
         yet, so update the service before its callers:\n  \
           - a newer caller can call `count`, which an older service does not have: `Refused`\n\
         `asterion api accept` accepts them\n"
    );
    assert_eq!(asterion(&["api", "accept"], &folder).code, Some(0));
    assert_eq!(asterion(&["api", "check"], &folder).code, Some(0));
}

// [PRG-26]
#[test]
fn a_change_that_older_callers_cannot_use_needs_another_version() {
    let folder = package("api_breaking", BOTH, "1");
    assert_eq!(asterion(&["api", "accept"], &folder).code, Some(0));
    let accepted = fs::read_to_string(folder.join("api.lock")).unwrap();
    write(&folder, STATS, "1");
    let error = "error: an older caller cannot use these changes of `lib.Notes`, whose version \
                 is still \"1\":\n  \
                   - an older caller can call `count`, which the service does not have: \
                 `Refused`\n\
                 change the version in `api`, so that older callers get `OtherVersion` and load \
                 again (PRG-26)\n";
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!((checked.code, checked.err.as_str()), (Some(1), error));
    assert_eq!(
        checked.out,
        "`lib.Notes` differs from `api.lock`:\n  - call count() -> i32\n"
    );
    let refused = asterion(&["api", "accept"], &folder);
    assert_eq!((refused.code, refused.err.as_str()), (Some(1), error));
    assert_eq!(
        fs::read_to_string(folder.join("api.lock")).unwrap(),
        accepted
    );
    write(&folder, STATS, "2");
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!((checked.code, checked.err.as_str()), (Some(1), ""));
    assert_eq!(
        checked.out,
        "`lib.Notes` differs from `api.lock`:\n  \
           - api lib.Notes at \"/api/notes\" version \"1\"\n  \
           - call count() -> i32\n  \
           + api lib.Notes at \"/api/notes\" version \"2\"\n\
         the version changed from \"1\" to \"2\", so an older caller gets `OtherVersion` and \
         loads again instead of meeting these changes:\n  \
           - an older caller can call `count`, which the service does not have: `Refused`\n\
         `asterion api accept` accepts them\n"
    );
    assert_eq!(asterion(&["api", "accept"], &folder).code, Some(0));
}

// [PRG-26]
#[test]
fn there_is_nothing_to_accept_without_an_api() {
    let folder = helpers::folder_with(
        "api_none",
        &[
            ("asterion.toml", &manifest("plain", &[])),
            ("src/lib.ast", "pub fn one() -> i32 { 1 }\n"),
        ],
    );
    let accepted = asterion(&["api", "accept"], &folder);
    assert_eq!(accepted.code, Some(1));
    assert_eq!(
        accepted.err,
        "the package has no effect with `deriving (Remote)`, so it has no API to accept\n"
    );
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!(
        (checked.code, checked.out.as_str()),
        (
            Some(0),
            "the package has no effect with `deriving (Remote)`\n"
        )
    );
    assert!(!folder.join("api.lock").exists());
}

// [PRG-26]
#[test]
fn an_accepted_api_that_cannot_be_read_is_an_error() {
    let folder = package("api_unreadable", STATS, "1");
    fs::write(
        folder.join("api.lock"),
        "api lib.Notes at \"/api/notes\" version \"1\"\n  call count(\n",
    )
    .unwrap();
    let checked = asterion(&["api", "check"], &folder);
    assert_eq!(checked.code, Some(1));
    assert_eq!(
        checked.err,
        "`api.lock` cannot be read: line 2 does not have the form of the description. Remove it, \
         and `asterion api accept` writes it anew\n"
    );
}

// [PRG-25]
#[test]
fn a_path_and_a_version_that_cannot_be_read_are_said() {
    let folder = helpers::folder_with(
        "api_unread",
        &[
            ("asterion.toml", &manifest("notes", &[])),
            (
                "src/lib.ast",
                "pub effect Notes { fn count() -> i32 } deriving (Remote)\n",
            ),
        ],
    );
    let described = asterion(&["api", "describe"], &folder);
    assert_eq!(described.code, Some(0));
    assert_eq!(
        described.out,
        "api lib.Notes at ? version ?\n  call count() -> i32\n"
    );
    assert_eq!(
        described.err,
        "the path and the version of `lib.Notes` cannot be read: its module has no function \
         `api`. `asterion api check` needs `pub fn api() -> Api { Api { path: \"...\", version: \
         \"...\" } }` next to the effect\n"
    );
}

// [PRG-27]
#[test]
fn a_build_warns_about_a_change_that_needs_another_version() {
    let folder = package("api_warned", BOTH, "1");
    assert_eq!(asterion(&["api", "accept"], &folder).code, Some(0));
    write(&folder, STATS, "1");
    let warning = "warning: an older caller cannot use a change of `lib.Notes`, whose version is \
                   still \"1\" (PRG-27): an older caller can call `count`, which the service \
                   does not have: `Refused`\n";
    let tested = asterion(&["test"], &folder);
    assert_eq!(tested.code, Some(0), "{}", tested.err);
    assert!(tested.err.starts_with(warning), "{}", tested.err);
    let built = asterion(&["build"], &folder);
    assert!(built.err.starts_with(warning), "{}", built.err);
    // A change that older callers can use is no warning.
    write(&folder, &format!("{BOTH}\n  fn total() -> i32"), "1");
    let tested = asterion(&["test"], &folder);
    assert_eq!(
        (tested.code, tested.err.contains("warning")),
        (Some(0), false)
    );
}
