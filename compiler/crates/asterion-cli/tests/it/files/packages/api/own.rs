//! `std/net/remote` as a package that anybody could have written.

use std::fs;
use std::path::{Path, PathBuf};

use crate::files::packages::helpers::{self, manifest};
use crate::program;

/// The files of the library that a call needs.
const FILES: [&str; 4] = ["api", "feed", "incoming", "service"];

const INDEX: &str = "pub import api (Api, CallProblem, api)\n\
                     pub import feed (Feed)\n\
                     pub import incoming (IncomingCall, allowing, answer)\n\
                     pub import service (CalledService, OutgoingCall, here, service)\n";

fn repository(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    fs::read_to_string(root.join(path)).unwrap()
}

/// A package `own_remote` with a copy of the library, and a program that uses it in its place.
fn with_copy(name: &str, code: &str) -> PathBuf {
    let copies = FILES.map(|file| {
        let text = repository(&format!("stdlib/src/net/remote/{file}.ast"));
        let path = format!("own_remote/src/{file}.ast");
        (path, text.replace("import std/net/remote/", "import "))
    });
    let code = code
        .replace("import std/net/remote (", "import own_remote (")
        .replace("remote.", "own_remote.");
    let program = manifest("program", &["own_remote"]);
    let effects = ["Async", "Http", "HttpStream"];
    let program = helpers::allowing(&program, "own_remote", &effects);
    let own = manifest("own_remote", &[]);
    let mut files = vec![
        ("own_remote/asterion.toml", own.as_str()),
        ("own_remote/src/lib.ast", INDEX),
        ("program/asterion.toml", program.as_str()),
        ("program/src/main.ast", code.as_str()),
    ];
    files.extend(
        copies
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str())),
    );
    helpers::folder_with(name, &files).join("program")
}

fn asterion(command: &str, folder: &Path) -> String {
    let output = program::asterion(&[command, folder.to_str().unwrap()]);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    String::from_utf8(output.stdout).unwrap()
}

// [PRG-20]
#[test]
fn an_ordinary_package_can_take_the_place_of_the_library() {
    let code = repository("tests/conformance/programs/PRG_20_an_api_by_hand.ast");
    let folder = with_copy("remote_by_hand", &format!("{code}\nfn main() {{}}\n"));
    let tested = asterion("test", &folder);
    assert!(tested.ends_with("4 of 4 tests passed\n"), "{tested}");
}

// [PRG-20], [PRG-24]
#[test]
fn an_ordinary_package_can_send_and_answer_feeds() {
    let code = include_str!("../../conformance/web/programs/feed.ast");
    let folder = with_copy("remote_feeds", code);
    assert_eq!(asterion("run", &folder), "tea cake\ntea cake\n503\n503\n");
}
