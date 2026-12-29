//! Random pages in Chrome: a draw gives the same page as one from the start, whatever was there
//! before.

use std::fs;
use std::path::Path;

use crate::files::folder;
use crate::files::packages::dev::{board, helpers};
use crate::files::system::web_server::notes_page;

// [PRG-212]
#[test]
fn a_page_that_changes_is_as_one_drawn_from_the_start() {
    let Some(chrome) = notes_page::chrome() else {
        return;
    };
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/packages/dev/drawn");
    let place = folder::empty("dev_drawn");
    let folder = place.join("drawn");
    notes_page::copy(&scripts, &folder);
    let profile = place.join("chrome");
    fs::create_dir_all(&profile).unwrap();
    let dev = helpers::start(&folder, &[]);
    let printed = board::node(
        &[scripts.join("drawn.mjs").to_str().unwrap()],
        &[
            ("BASE", &format!("http://127.0.0.1:{}", dev.port)),
            ("CHROME", chrome.to_str().unwrap()),
            ("PROFILE", profile.to_str().unwrap()),
        ],
    );
    assert_eq!(printed, "400 pages were as if drawn from the start\n");
}
