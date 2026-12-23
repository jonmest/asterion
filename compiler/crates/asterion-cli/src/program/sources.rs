//! The source files of a package.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use asterion_compile::{Excerpt, Origin, Source};
use asterion_doc::examples::{self, Example};

use crate::{disk, text};

/// Which files of a package are read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Files {
    /// Those of a normal build.
    Program,
    /// Also its test files. A single file is then a module with its own name.
    WithTests,
    /// All of these at once, to look for problems. A single file is the program.
    Everything,
}

/// Reads the source files of the package at `path`. `None` if one of them cannot be read.
pub(crate) fn sources(
    path: &Path,
    files: Files,
    err: &mut impl Write,
) -> io::Result<Option<Vec<Source>>> {
    let root = root(path);
    // The modules in `tests/` next to `src/` have paths that start with `tests/`.
    let tests = path.join("tests");
    let src_tests = root.join("tests");
    let has_tests = files != Files::Program && root != path && disk::is_folder(&tests);
    // Without the test files, nothing has the same path.
    if has_tests && disk::is_folder(&src_tests) {
        let message = "this package has both `src/tests` and `tests`, whose modules both start \
                       with `tests/`: rename the folder `src/tests`";
        writeln!(err, "{}: {message}", path.display())?;
        return Ok(None);
    }
    let folders = [
        (root.clone(), root.clone(), Origin::Source),
        (tests, path.to_owned(), Origin::Tests),
    ];
    let count = if has_tests { 2 } else { 1 };
    let mut sources = Vec::new();
    for (folder, root, origin) in folders.iter().take(count) {
        let found = match disk::source_files(folder) {
            Ok(found) => found,
            Err(error) => {
                writeln!(err, "{}: {error}", folder.display())?;
                return Ok(None);
            }
        };
        for file in &found {
            // A single file is the program, whatever it is called (PRG-01).
            let is_program = files != Files::WithTests && file == folder;
            let module = if is_program {
                "main".to_owned()
            } else {
                module(file, root)
            };
            let test_module = *origin == Origin::Tests || has_test_name(&module);
            if files == Files::Program && test_module {
                continue;
            }
            let Some(text) = text::read(file, err)? else {
                return Ok(None);
            };
            sources.push(Source {
                path: file.to_string_lossy().into_owned(),
                module,
                text,
                origin: *origin,
            });
        }
    }
    Ok(Some(sources))
}

/// The examples in the comments of some files, which are tests (CMD-05).
pub(super) fn examples(sources: &[Source]) -> Vec<Excerpt> {
    let of_file = |source: &Source| {
        let found = examples::find(&source.text).into_iter();
        let found = found.map(|Example { name, lines }| Excerpt::example(source, lines, &name));
        found.collect::<Vec<_>>()
    };
    sources.iter().flat_map(of_file).collect()
}

/// The folder that the paths of modules start from (MOD-01), or a single file.
pub(crate) fn root(path: &Path) -> PathBuf {
    let src = path.join("src");
    if src.is_dir() { src } else { path.to_owned() }
}

/// The folder of the package at `path` that contains its files of foreign code.
pub(super) fn folder(path: &Path) -> PathBuf {
    around(&root(path))
}

/// The folder `path`, or the one that the file `path` is in.
pub(super) fn around(path: &Path) -> PathBuf {
    if path.is_dir() {
        return path.to_owned();
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    parent.unwrap_or(Path::new(".")).to_owned()
}

/// The path of the module in `file`, which is in the package in `folder` (MOD-01, MOD-03).
pub(crate) fn module_of(folder: &Path, file: &Path) -> io::Result<String> {
    let (folder, file) = (disk::full_path(folder)?, disk::full_path(file)?);
    let source = folder.join("src");
    let root = if file.starts_with(&source) {
        &source
    } else {
        &folder
    };
    Ok(module(&file, root))
}

/// The path of the module in `file`, such as `domain/order`, or `yaml` for `yaml/lib.ast` (MOD-01).
fn module(file: &Path, root: &Path) -> String {
    let inside = file.strip_prefix(root).unwrap_or(file);
    let path = if inside.as_os_str().is_empty() {
        Path::new(file.file_name().unwrap_or_default())
    } else {
        inside
    };
    let parts = path.iter().map(|part| part.to_string_lossy());
    asterion_compile::module_of_path(&parts.collect::<Vec<_>>().join("/"))
}

/// Whether the last part of a module path ends in `_test` (MOD-03).
fn has_test_name(module: &str) -> bool {
    let name = module.rsplit_once('/').map_or(module, |(_, name)| name);
    name.ends_with("_test")
}
