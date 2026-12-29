//! A page in more tabs of Chrome than a browser has connections to one server, while `asterion dev` runs.

use std::fs;
use std::path::Path;

use crate::files::folder;
use crate::files::packages::dev::{board, helpers};
use crate::files::system::web_server::notes_page;

// [PKG-22]
#[test]
fn tabs_that_nobody_sees_keep_no_connection_and_are_loaded_again_later() {
    let Some(chrome) = notes_page::chrome() else {
        return;
    };
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/packages/dev/tabs");
    let place = folder::empty("dev_tabs");
    let folder = place.join("tabs");
    notes_page::copy(&scripts, &folder);
    let profile = place.join("chrome");
    fs::create_dir_all(&profile).unwrap();
    let dev = helpers::start(&folder, &[]);
    let printed = board::node(
        &[scripts.join("tabs.mjs").to_str().unwrap()],
        &[
            ("BASE", &format!("http://127.0.0.1:{}", dev.port)),
            ("SOURCE", folder.join("src/main.ast").to_str().unwrap()),
            ("CHROME", chrome.to_str().unwrap()),
            ("PROFILE", profile.to_str().unwrap()),
        ],
    );
    assert_eq!(
        printed,
        "eight tabs were loaded\neach was loaded again when somebody saw it\n"
    );
}
