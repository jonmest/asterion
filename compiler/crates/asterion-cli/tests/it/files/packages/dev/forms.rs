//! The page of `forms/`, which has every kind of field, used in Chrome with a keyboard and a mouse
//! while `asterion dev` runs.

use std::fs;
use std::path::Path;

use crate::files::folder;
use crate::files::packages::dev::{board, helpers};
use crate::files::system::web_server::notes_page;

// [PRG-94], [PRG-204], [PRG-205], [PRG-208], [PRG-209], [PRG-210], [PRG-212], [PKG-22]
#[test]
fn a_page_is_used_with_a_keyboard_in_a_browser() {
    let Some(chrome) = notes_page::chrome() else {
        return;
    };
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/packages/dev/forms");
    let place = folder::empty("dev_forms");
    let folder = place.join("forms");
    notes_page::copy(&scripts, &folder);
    let profile = place.join("chrome");
    fs::create_dir_all(&profile).unwrap();
    let dev = helpers::start(&folder, &[]);
    let base = format!("http://127.0.0.1:{}", dev.port);
    let printed = board::node(
        &[scripts.join("forms.mjs").to_str().unwrap()],
        &[
            ("BASE", &base),
            ("DIST", folder.join("dist").to_str().unwrap()),
            ("CHROME", chrome.to_str().unwrap()),
            ("PROFILE", profile.to_str().unwrap()),
        ],
    );
    assert!(printed.ends_with("all steps passed\n"), "{printed}");
}
