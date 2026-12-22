//! Runs programs with a JavaScript file.

use std::fs;

use crate::files::folder;
use crate::files::run::{self, Outcome};

/// Runs a program with the module `main` and the JavaScript file `page.js` next to it.
pub(crate) fn run_with_page(name: &str, main: &str, page: &str) -> Outcome {
    let folder = folder::empty(name);
    fs::write(folder.join("src/main.ast"), main).unwrap();
    fs::write(folder.join("src/page.js"), page).unwrap();
    run::run_page(&folder)
}
