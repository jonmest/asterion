//! The files of the standard library, which are inside the compiler.

use super::generated::FILES;

const PRELUDE: &str = include_str!("../../../../../stdlib/src/prelude.ast");

/// The end of the path of a file that is the module of its folder (MOD-01).
const OF_FOLDER: &str = "/lib";

/// The standard library that the compiler brings: the path and the text of each module, in a
/// fixed order. The prelude is the first one.
pub fn library() -> impl Iterator<Item = (&'static str, &'static str)> {
    let modules = FILES.iter();
    let modules = modules.map(|(path, text)| (path.strip_suffix(OF_FOLDER).unwrap_or(path), *text));
    [("prelude", PRELUDE)].into_iter().chain(modules)
}

/// The path of the file of a module of the standard library: `std/core/list.ast` for `std/core/list`, and
/// `std/encoding/yaml/lib.ast` for `std/encoding/yaml`, which is a folder.
#[must_use]
pub fn library_path(module: &str) -> String {
    let mut files = FILES.iter();
    let of_folder = files.any(|(path, _)| path.strip_suffix(OF_FOLDER) == Some(module));
    let end = if of_folder { OF_FOLDER } else { "" };
    format!("{module}{end}.ast")
}
