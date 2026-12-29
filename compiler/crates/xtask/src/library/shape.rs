//! What a module of the library looks like: its size, its folder, and its beginning.

use asterion_syntax::ast::Item;

use crate::library::modules::Module;
use crate::library::{FOLDERS, Finding};

/// The most lines of a file.
const MAX_LINES: usize = 500;

/// What belongs to no folder: it has to be imported from every module of the library, or it is only
/// for programs that the compiler makes.
pub(super) fn findings(modules: &[Module]) -> Vec<Finding> {
    let mut found = Vec::new();
    for module in modules {
        let path = &module.path;
        if module.lines > MAX_LINES {
            found.push(format!("{path}: the file has more than {MAX_LINES} lines"));
        }
        let folder = folder(module.name());
        if folder.is_none() {
            found.push(format!(
                "{path}: it is in none of the folders of the library"
            ));
        }
        for import in &module.imports {
            if self::folder(import) > folder && folder.is_some() {
                found.push(format!(
                    "{path}: it needs `{import}`, whose folder comes later"
                ));
            }
        }
        if module.is_index() && module.items.iter().any(is_code) {
            found.push(format!("{path}: a `lib.ast` only passes on"));
        }
        if module.is_for_all() && !module.has_example {
            found.push(format!("{path}: it begins without an example"));
        }
    }
    found
}

fn is_code(item: &Item) -> bool {
    !matches!(item, Item::Test(_))
}

/// The place of the folder of a module among all of them.
fn folder(path: &str) -> Option<usize> {
    let name = path.strip_prefix("std/")?.split('/').next()?;
    FOLDERS.iter().position(|folder| *folder == name)
}
