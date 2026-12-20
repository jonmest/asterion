//! The notes page in a real browser with the notes service of the native target (decision 0029):
//! the steps of `notes_page.mjs`, which `native_service.mjs` gives the native service. Without
//! Chrome the test passes, as `notes_page.rs` does. Needs the runtime library next to `asterion`:
//! `just runtime`.

use std::fs;
use std::path::Path;
use std::process::Command;

use super::notes_page::{build, chrome, copy};
use crate::files::folder;

/// Ends the services that `native_service.mjs` started and left.
fn end_services(pids: &Path) {
    let listed = fs::read_to_string(pids).unwrap_or_default();
    for pid in listed.lines() {
        let ended = Command::new("kill").arg(pid).output();
        drop(ended);
    }
}

// [PRG-18], [PRG-24]
#[test]
fn the_notes_page_works_with_the_native_service() {
    let Some(chrome) = chrome() else {
        return;
    };
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples");
    let place = folder::empty("system_native_notes_page");
    for example in ["notes_shared", "notes_components", "notes_api", "ui"] {
        copy(&examples.join(example), &place.join(example));
    }
    build(&place.join("notes_components"));
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "native"])
        .arg(place.join("notes_api"))
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let work = place.join("work");
    fs::create_dir_all(&work).unwrap();
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/system/web_server");
    let pids = place.join("pids");
    let ran = Command::new("node")
        .arg(scripts.join("notes_page.mjs"))
        .env("CHROME", &chrome)
        .env("SERVICE", scripts.join("native_service.mjs"))
        .env("NATIVE_SERVICE", place.join("notes_api/dist/notes_api"))
        .env("NATIVE_PIDS", &pids)
        .env("PAGE", place.join("notes_components"))
        .env("WORK", &work)
        .output()
        .unwrap();
    end_services(&pids);
    assert!(
        ran.status.success(),
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
}
