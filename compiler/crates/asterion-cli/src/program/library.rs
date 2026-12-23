//! The standard library when it is itself what somebody works on or reads (PKG-24).

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use asterion_compile::{Origin, Source};

use crate::packages::manifest;
use crate::{disk, text};

/// The module that has no `std/` before its name.
const PRELUDE: &str = "prelude";

/// Files that the folder of every standard library has, and that of a program does not: the
/// prelude, and the modules of types that are built into the language.
const FILES: [&str; 4] = ["prelude.ast", "array.ast", "i32.ast", "string.ast"];

/// The folder of the standard library that `path` is a file or folder of. `None` if it belongs to
/// a package or a program.
pub(crate) fn around(path: &Path) -> Option<PathBuf> {
    // A file that is only in an editor yet has a folder.
    let full = disk::full_path(path).unwrap_or_else(|_| path.to_owned());
    let has_all = |folder: &Path| FILES.iter().all(|file| disk::is_file(&folder.join(file)));
    let depth = full.ancestors().position(has_all)?;
    let folder = full.ancestors().nth(depth)?;
    // The modules of a package are in its folder, or in `src` there.
    let is_package = |folder: &Path| disk::is_file(&folder.join(manifest::FILE));
    if folder.ancestors().take(2).any(is_package) {
        return None;
    }
    // As it was written, if that is enough, for messages with short paths.
    let written = path.ancestors().nth(depth);
    let written = written.filter(|folder| !folder.as_os_str().is_empty() && has_all(folder));
    Some(written.unwrap_or(folder).to_owned())
}

/// The modules of the standard library in `folder`, each with its whole path, such as `std/list`.
/// `None` if one of them cannot be read, which is then written to `err`.
pub(crate) fn sources(folder: &Path, err: &mut impl Write) -> io::Result<Option<Vec<Source>>> {
    let mut sources = Vec::new();
    for file in disk::source_files(folder)? {
        let Some(text) = text::read(&file, err)? else {
            return Ok(None);
        };
        let name = asterion_compile::module_of_path(&disk::name_inside(folder, &file)?);
        let module = if name == PRELUDE {
            name
        } else {
            format!("std/{name}")
        };
        sources.push(Source {
            path: file.to_string_lossy().into_owned(),
            module,
            text,
            origin: Origin::Source,
        });
    }
    Ok(Some(sources))
}

/// Says which two files are the same module, such as `yaml.ast` and `yaml/lib.ast`, if there are
/// such (MOD-01).
pub(crate) fn same_module(sources: &[Source]) -> Option<String> {
    let mut known: BTreeMap<&str, &Source> = BTreeMap::new();
    let mut sources = sources.iter();
    sources.find_map(|source| {
        let first = known.insert(&source.module, source)?;
        let (first, second, module) = (&first.path, &source.path, &source.module);
        Some(format!(
            "`{first}` and `{second}` are both the module `{module}`"
        ))
    })
}
