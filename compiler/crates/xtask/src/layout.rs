//! Checks how code is divided into folders and files, and what files import from each other.

use std::collections::{BTreeMap, BTreeSet};

use crate::Result;
use crate::files::{Repository, TextFile};

const MAX_FILES: usize = 12;

/// Reports folders with too many files, code in the main files of folders, and imported functions.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let files = repository.rust_files()?;
    let mut problems = large_folders(&files);
    let modules = modules(&files);
    for file in &files {
        if is_main_file(&file.path, &files)
            && let Some(line) = first_line_of_code(&file.text)
        {
            problems.push(format!(
                "{}:{line}: move this code to a file in the folder (WS-14)",
                file.path
            ));
        }
        for name in imported_functions(&file.text, &modules) {
            problems.push(format!(
                "{}: import the module of `{name}`, and write `module::{name}(...)` (STD-24)",
                file.path
            ));
        }
    }
    Ok(problems)
}

/// Reports folders with so many files that they should be grouped (WS-14).
fn large_folders(files: &[TextFile]) -> Vec<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for file in files {
        if let Some((folder, _)) = file.path.rsplit_once('/') {
            *counts.entry(folder).or_default() += 1;
        }
    }
    let mut problems = Vec::new();
    for (folder, count) in counts {
        if count > MAX_FILES {
            problems.push(format!(
                "{folder}: {count} files, the limit is {MAX_FILES} (WS-14)"
            ));
        }
    }
    problems
}

/// The names of all files and crates, which are the names of modules.
fn modules(files: &[TextFile]) -> BTreeSet<&str> {
    let parts = files.iter().flat_map(|file| file.path.split('/'));
    parts
        .map(|part| part.strip_suffix(".rs").unwrap_or(part))
        .collect()
}

/// Whether a file is `lib.rs`, or has a folder of the same name.
fn is_main_file(path: &str, files: &[TextFile]) -> bool {
    if path.ends_with("/lib.rs") {
        return true;
    }
    let Some(folder) = path.strip_suffix(".rs") else {
        return false;
    };
    files.iter().any(|file| {
        let inside = file.path.strip_prefix(folder);
        inside.is_some_and(|rest| rest.starts_with('/'))
    })
}

/// The number of the first line that is not a comment, an attribute, `mod`, or `use`.
fn first_line_of_code(text: &str) -> Option<usize> {
    // What ends the attribute or import that the line before belongs to.
    let mut open: Option<char> = None;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        let end = open.or_else(|| {
            if line.starts_with('#') {
                Some(']')
            } else if is_import(line) {
                Some(';')
            } else {
                None
            }
        });
        match end {
            Some(end) => open = (!line.ends_with(end)).then_some(end),
            None if line.is_empty() || line.starts_with("//") => {}
            None => return Some(index + 1),
        }
    }
    None
}

/// Whether a line starts with `mod` or `use`, after `pub` or `pub(crate)`.
fn is_import(line: &str) -> bool {
    let line = line.strip_prefix("pub").unwrap_or(line);
    let line = line.strip_prefix("(crate)").unwrap_or(line).trim_start();
    line.starts_with("mod ") || line.starts_with("use ")
}

/// The functions of our own crates that a file imports. Names that it passes on with `pub use` do
/// not count.
fn imported_functions<'text>(text: &'text str, modules: &BTreeSet<&str>) -> Vec<&'text str> {
    let mut functions = Vec::new();
    for statement in text.split(';') {
        let Some((_, path)) = statement.rsplit_once("\nuse ") else {
            continue;
        };
        if !path.starts_with("crate::") && !path.starts_with("asterion_") {
            continue;
        }
        let Some((_, names)) = path.rsplit_once("::") else {
            continue;
        };
        for name in names.trim_matches(['{', '}']).split(',') {
            let name = name.trim();
            let is_lowercase = name.starts_with(|first: char| first.is_ascii_lowercase());
            let is_macro = text.contains(&format!("{name}!"));
            if is_lowercase && !is_macro && name != "self" && !modules.contains(name) {
                functions.push(name);
            }
        }
    }
    functions
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{MAX_FILES, TextFile};

    fn file(path: &str) -> TextFile {
        TextFile {
            path: path.to_owned(),
            text: String::new(),
        }
    }

    #[test]
    fn large_folders_are_reported() {
        let mut files: Vec<_> = (0..MAX_FILES)
            .map(|number| file(&format!("a/{number}.rs")))
            .collect();
        files.push(file("a/b/c.rs"));
        assert!(super::large_folders(&files).is_empty());
        files.push(file("a/d.rs"));
        assert_eq!(super::large_folders(&files).len(), 1);
    }

    #[test]
    fn main_files_have_a_folder() {
        let files = [
            file("src/lib.rs"),
            file("src/types.rs"),
            file("src/types/ty.rs"),
        ];
        assert!(super::is_main_file("src/lib.rs", &files));
        assert!(super::is_main_file("src/types.rs", &files));
        assert!(!super::is_main_file("src/type.rs", &files));
        assert!(!super::is_main_file("src/types/ty.rs", &files));
    }

    #[test]
    fn main_files_only_list_what_is_inside() {
        let list = "//! Text.\n\n#![expect(\n    lint,\n)]\n\npub(crate) mod a;\npub use a::{\n    B,\n};\n";
        assert_eq!(super::first_line_of_code(list), None);
        assert_eq!(super::first_line_of_code("mod a;\n\nstruct B;\n"), Some(3));
    }

    #[test]
    fn imported_functions_are_found() {
        let modules = BTreeSet::from(["names", "ast"]);
        let functions = |text| super::imported_functions(text, &modules);
        assert_eq!(functions("\nuse crate::names::find;\n"), ["find"]);
        assert_eq!(
            functions("\nuse asterion_syntax::{\n    Tree, ast, parse,\n};\n"),
            ["parse"]
        );
        assert!(functions("\nuse crate::names::{self, Names};\nuse std::mem::take;\n").is_empty());
        assert!(functions("\npub use crate::names::find;\n").is_empty());
        assert!(functions("\nuse asterion_diag::ice;\nfn f() { ice!() }").is_empty());
    }
}
