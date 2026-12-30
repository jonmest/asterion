//! Helpers for the tests of packages.

use std::fs;
use std::path::PathBuf;

use crate::files::folder;
use crate::files::run::run;

/// Creates the folder `name` with `files` in it: the path of each, and its content.
pub(crate) fn folder_with(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let folder = folder::empty(name);
    for (path, content) in files {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    folder
}

/// An `asterion.toml` with a name and dependencies in folders next to the package.
pub(crate) fn manifest(name: &str, dependencies: &[&str]) -> String {
    let lines = dependencies
        .iter()
        .map(|dependency| format!("{dependency} = {{ path = \"../{dependency}\" }}\n"));
    let lines: String = lines.collect();
    format!("[package]\nname = \"{name}\"\n\n[dependencies]\n{lines}")
}

/// The same for a page, or for a package that calls JavaScript (PKG-03).
pub(crate) fn page_manifest(name: &str, dependencies: &[&str]) -> String {
    let targets = format!("name = \"{name}\"\ntargets = [\"browser\"]\n");
    manifest(name, dependencies).replacen(&format!("name = \"{name}\"\n"), &targets, 1)
}

/// The `asterion.toml` in `text` whose line of `dependency`, which has only its folder, allows these
/// system effects.
pub(crate) fn allowing(text: &str, dependency: &str, effects: &[&str]) -> String {
    let line = |allows: &str| format!("{dependency} = {{ path = \"../{dependency}\"{allows} }}\n");
    let effects: Vec<_> = effects
        .iter()
        .map(|effect| format!("\"{effect}\""))
        .collect();
    let allowed = text.replace(
        &line(""),
        &line(&format!(", allows = [{}]", effects.join(", "))),
    );
    assert_ne!(allowed, text, "there is no such line");
    allowed
}

/// What `asterion run` says about packages that cannot be used.
pub(crate) fn problem(name: &str, files: &[(&str, &str)]) -> String {
    let folder = folder_with(name, files);
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.code, Some(1), "{}", outcome.errors);
    assert_eq!(outcome.output, "");
    let folder = format!("{}/", folder.display());
    outcome.errors.replace(&folder, "")
}
