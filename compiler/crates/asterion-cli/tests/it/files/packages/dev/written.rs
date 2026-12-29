//! A page that a service wrote, in Chrome: what a person does before its script runs, and with an input method.

use std::fs;
use std::path::Path;

use crate::commands;
use crate::files::folder;
use crate::files::packages::dev::{board, helpers};
use crate::files::system::web_server::notes_page;

// [PRG-202], [PRG-203], [PRG-204], [PRG-205], [PRG-208], [PRG-212]
#[test]
fn a_page_that_a_service_wrote_keeps_what_a_person_did() {
    let Some(chrome) = notes_page::chrome() else {
        return;
    };
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/packages/dev/written");
    let place = folder::empty("dev_written");
    let folder = place.join("written");
    notes_page::copy(&scripts, &folder);
    // `first.html` is what a service writes, and `index.html` has it as such a page has.
    let tested = commands::asterion(&["test"], &folder);
    assert_eq!(tested.code, Some(0), "{}{}", tested.output, tested.errors);
    let first = fs::read_to_string(folder.join("src/first.html")).unwrap();
    let index = fs::read_to_string(folder.join("index.html")).unwrap();
    fs::write(
        folder.join("index.html"),
        index.replace("FIRST PAGE", first.trim_end()),
    )
    .unwrap();
    let profile = place.join("chrome");
    fs::create_dir_all(&profile).unwrap();
    let dev = helpers::start(&folder, &[]);
    let printed = board::node(
        &[scripts.join("written.mjs").to_str().unwrap()],
        &[
            ("BASE", &format!("http://127.0.0.1:{}", dev.port)),
            ("CHROME", chrome.to_str().unwrap()),
            ("PROFILE", profile.to_str().unwrap()),
        ],
    );
    assert!(printed.ends_with("all steps passed\n"), "{printed}");
}
