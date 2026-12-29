//! The list of the files of the standard library, and the pages that say what it offers.

use std::fmt::Write as _;

use asterion_doc::{ModuleText, markdown};

use crate::Result;
use crate::files::Repository;

/// The folder of the library.
const FOLDER: &str = "stdlib/src";

const START: &str = "\
# The standard library

What every program can use, module by module: each public type, effect, trait, and function with \
the comment above it. Under each type, `Traits:` lists the public traits that it implements, \
derived or written anywhere in the library. A function of the module of a type is called on a value, so `text.trim()` \
is `trim` of `std/core/string` (`[EXP-39]`). `std/web/page` and what is below it have [a page of their \
own](6-pages.md). `asterion doc` shows the same in a terminal and as a website.

This page is generated from `stdlib/src/` by `cargo xtask codegen`. Do not edit it.
";

const PAGES_START: &str = "\
# The library for pages

Each public type, effect, and function of `std/web/page`, which a page is written with, and of the \
three modules beside it: `browser` runs a page, `server` writes it in a service, and `visit` uses \
it in a test. [Start](0-start.md) makes a page with them, and part 8 of [the \
language](1-language.md) explains them. A function of the module of a type is called on a value \
(`[EXP-39]`).

This page is generated from `stdlib/src/web/page/` by `cargo xtask codegen`. Do not edit it.
";

/// The list of the files of the library for the compiler, each with the path of its module. A file
/// `lib.ast` keeps its name there.
pub(super) fn files(repository: &Repository) -> Result<String> {
    let mut out = String::from(
        "//! The files of the standard library. Generated from `stdlib/src/` by `cargo xtask \
         codegen`. Do not edit it.\n\n\
         /// Each file but the prelude: its path without `.ast`, and its text.\n\
         pub(super) const FILES: &[(&str, &str)] = &[\n",
    );
    for file in repository.files(FOLDER, "ast")? {
        let name = file.path.trim_start_matches(FOLDER).trim_start_matches('/');
        let name = name.trim_end_matches(".ast");
        if name != "prelude" {
            writeln!(
                out,
                "    (\"std/{name}\", include_str!(\"../../../../../{}\")),",
                file.path
            )?;
        }
    }
    out.push_str("];\n");
    Ok(out)
}

/// The page of the standard library without its library for pages.
pub(super) fn page(repository: &Repository) -> Result<String> {
    page_of(repository, START, |name| !is_for_pages(name))
}

/// The page of `std/web/page` and every module below it.
pub(super) fn pages(repository: &Repository) -> Result<String> {
    page_of(repository, PAGES_START, is_for_pages)
}

/// Whether the module `name` of the standard library is for web pages.
fn is_for_pages(name: &str) -> bool {
    name == "web/page" || name.starts_with("web/page/")
}

/// The page of the modules that `is_there` takes by their names.
fn page_of(
    repository: &Repository,
    start: &str,
    is_there: impl Fn(&str) -> bool,
) -> Result<String> {
    let mut files = repository.files(FOLDER, "ast")?;
    files.retain(|file| is_there(name_of(&file.path)));
    // The prelude comes first, because every program has it, and a module before what is below it.
    files.sort_by_key(|file| {
        let name = name_of(&file.path);
        (name != "prelude", name.to_owned())
    });
    let paths: Vec<_> = files
        .iter()
        .map(|file| match name_of(&file.path) {
            "prelude" => "prelude".to_owned(),
            name => format!("std/{name}"),
        })
        .collect();
    let modules = files.iter().zip(&paths).map(|(file, path)| ModuleText {
        package: "std",
        path,
        text: &file.text,
    });
    let modules = asterion_doc::read(&modules.collect::<Vec<_>>());
    Ok(markdown::page(start, &modules))
}

/// The name of the module in the file `path`, such as `http/route`, or `yaml` for `yaml/lib.ast`.
fn name_of(path: &str) -> &str {
    let name = path.strip_prefix("stdlib/src/").unwrap_or(path);
    let name = name.trim_end_matches(".ast");
    name.strip_suffix("/lib").unwrap_or(name)
}
