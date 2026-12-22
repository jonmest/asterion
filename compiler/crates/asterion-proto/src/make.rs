//! The modules for `.proto` files.

use std::collections::BTreeSet;

use crate::files;
use crate::library;
use crate::problem::Problem;
use crate::write;

/// Gives the text of a `.proto` file for its path, if there is one.
pub type Load<'files> = dyn Fn(&str) -> Option<String> + 'files;

/// A module that was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    /// Its path without an ending, such as `shop/v1/orders`.
    pub path: String,
    /// Its code, before it is formatted.
    pub text: String,
}

/// Makes a module from each of these files, and from each other file whose types they use, unless
/// the standard library has those. `load` gives the text of a file for its path.
///
/// # Errors
///
/// Fails if a file cannot be read or does not follow the rules of Protocol Buffers.
pub fn make(wanted: &[String], load: &Load<'_>) -> Result<Vec<Module>, Problem> {
    let files = files::read(wanted, load)?;
    let mut needed: BTreeSet<&str> = wanted.iter().map(String::as_str).collect();
    // Each file comes after those that it imports.
    for file in files.all.iter().rev() {
        if needed.contains(file.path.as_str()) {
            needed.extend(files.used_by(file));
        }
    }
    let made = files
        .all
        .iter()
        .filter(|file| needed.contains(file.path.as_str()) && library::known(&file.path).is_none());
    Ok(made
        .map(|file| write::module(&write::path_of(&file.path), &[file], &files))
        .collect())
}

/// Makes a module of the standard library, such as `std/proto/known`, from the files that it has
/// the messages of. The modules in the standard library are what this gives.
///
/// # Errors
///
/// Fails if one of the files is broken.
pub fn of_library(module: &str) -> Result<Module, Problem> {
    let wanted: Vec<String> = library::files_of(module)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let files = files::read(&wanted, &|_| None)?;
    let own: Vec<_> = files
        .all
        .iter()
        .filter(|file| wanted.contains(&file.path))
        .collect();
    let mut made = write::module(module, &own, &files);
    // The part that a person wrote comes after it, and has its imports with the others.
    let imports = library::imports_of(module);
    made.text.insert_str(0, &library::head_of(module));
    made.text = made
        .text
        .replacen("\nimport ", &format!("\n{imports}import "), 1);
    Ok(made)
}
