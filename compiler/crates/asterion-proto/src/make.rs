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

impl Module {
    /// The module with declarations that only its package can import, for a package whose index passes
    /// on what others need.
    #[must_use]
    pub fn internal(self) -> Module {
        Module {
            text: self.text.replace("\npub ", "\npub(pkg) "),
            ..self
        }
    }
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
        .map(|file| {
            let mut made = write::module(&write::path_of(&file.path), &[file], &files);
            let head = format!(
                "/// Made by `asterion proto` from `{}`. Change that file, and not this one.\n",
                file.path
            );
            made.text.insert_str(0, &head);
            made
        })
        .collect())
}

/// Makes one of the [`library::MODULES`] of the standard library from the files that it has the
/// messages of. Its declarations are for the library, and an index passes on what others import.
///
/// # Errors
///
/// Fails if one of the files is broken.
pub fn of_library(module: &str) -> Result<Module, Problem> {
    let wanted: Vec<String> = library::files_of(module)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let files = files::read(&wanted, &library::text)?;
    let own: Vec<_> = files
        .all
        .iter()
        .filter(|file| wanted.contains(&file.path))
        .collect();
    let mut made = write::module(module, &own, &files);
    made.text.insert_str(0, &library::head_of(module));
    Ok(made.internal())
}
