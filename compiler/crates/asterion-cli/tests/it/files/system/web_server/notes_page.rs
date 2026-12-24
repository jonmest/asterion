//! The notes page in a real browser, with its service, a native program: `notes_page.mjs` drives it
//! in headless Chrome. Chrome is the
//! one tool of the tests that may be missing. Without it the test passes, and says so in one line
//! in `target/tmp/browser-test.txt`, which `just test` prints at its end, so that a test that did
//! not run never looks like one that passed.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::files::folder;

/// The names of Chrome on the `PATH`, in the order in which they are tried.
const BROWSERS: [&str; 3] = ["google-chrome", "chromium", "chromium-browser"];

/// Chrome: `ASTERION_CHROME`, or the first of `BROWSERS` on the `PATH`.
pub(crate) fn chrome() -> Option<PathBuf> {
    if let Some(chosen) = env::var_os("ASTERION_CHROME") {
        return Some(PathBuf::from(chosen));
    }
    let path = env::var_os("PATH")?;
    let folders: Vec<PathBuf> = env::split_paths(&path).collect();
    for name in BROWSERS {
        for folder in &folders {
            let found = folder.join(name);
            if found.is_file() {
                return Some(found);
            }
        }
    }
    None
}

/// Writes what happened to the browser test where `just test` reads it and prints it at its end.
fn report(line: &str) {
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("browser-test.txt");
    fs::write(file, format!("{line}\n")).unwrap();
}

/// Copies `from` into `to`, without what a build wrote.
pub(crate) fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        if path.is_dir() && name != "dist" {
            copy(&path, &to.join(name));
        } else if path.is_file() {
            fs::copy(&path, to.join(name)).unwrap();
        }
    }
}

fn build(folder: &Path) {
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
}

// [PRG-21], [PRG-23], [PRG-24], [PRG-207], [PRG-211], [PRG-212]
#[test]
fn the_notes_page_works_in_a_browser() {
    let Some(chrome) = chrome() else {
        report(
            "the browser test did not run: no Chrome was found; put google-chrome, chromium, or \
             chromium-browser on the PATH, or set ASTERION_CHROME to the browser",
        );
        return;
    };
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples");
    let place = folder::empty("system_notes_page");
    for example in ["notes_shared", "notes_components", "notes_api"] {
        copy(&examples.join(example), &place.join(example));
    }
    build(&place.join("notes_components"));
    build(&place.join("notes_api"));
    let work = place.join("work");
    fs::create_dir_all(&work).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/it/files/system/web_server/notes_page.mjs");
    let ran = Command::new("node")
        .arg(script)
        .env("CHROME", &chrome)
        .env("SERVICE", place.join("notes_api/dist/notes_api"))
        .env("PAGE", place.join("notes_components"))
        .env("WORK", &work)
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&ran.stdout);
    assert!(
        ran.status.success(),
        "{printed}{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    // The last line is the time of the script, as `3.5s all steps passed`.
    let took = printed.lines().last().and_then(|line| line.split_once(' '));
    let seconds = took.map_or("?", |(seconds, _)| seconds);
    report(&format!(
        "the browser test ran with {} in {seconds}",
        chrome.display()
    ));
}
