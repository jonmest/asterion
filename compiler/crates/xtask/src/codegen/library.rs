//! The pages that list what the standard library and the page library `ui` offer.

use asterion_doc::{ModuleText, markdown};

use crate::Result;
use crate::files::Repository;

const START: &str = "\
# The standard library

What every program can use, module by module: each public type, effect, trait, and function with \
the comment above it. Under each type, `Traits:` lists the public traits that it implements, \
derived or written anywhere in the library. A function of the module of a type is called on a value, so `text.trim()` \
is `trim` of `std/string` (`[EXP-39]`). For the page library `ui` of the examples, see \
[its page](6-ui.md). `asterion doc` shows the same in a terminal and as a website.

This page is generated from `stdlib/src/` by `cargo xtask codegen`. Do not edit it.
";

const UI_START: &str = "\
# The page library `ui`

What the pages of the examples use, module by module: each public type, effect, trait, and \
function with the comment above it. `ui` is an example package of the repository, not part of the \
standard library, and a package that uses it names it under `[dependencies]` and `[trust]` as \
part 8 of [the language](1-language.md) says. Under each type, `Traits:` lists the public traits \
that it implements. A function of the module of a type is called on a value, so `page.div` is \
called as `page.div { ... }` (`[EXP-39]`).

This page is generated from `examples/ui/src/` by `cargo xtask codegen`. Do not edit it.
";

/// The whole page of the standard library.
pub(super) fn page(repository: &Repository) -> Result<String> {
    page_of(repository, "stdlib/src", "std", START)
}

/// The whole page of the example page library `ui`.
pub(super) fn ui_page(repository: &Repository) -> Result<String> {
    page_of(repository, "examples/ui/src", "ui", UI_START)
}

/// The page of every module in `folder`, which others import as a part of `package`.
fn page_of(repository: &Repository, folder: &str, package: &str, start: &str) -> Result<String> {
    let mut files = repository.files(folder, "ast")?;
    files.retain(|file| !file.path.ends_with("_test.ast"));
    // The prelude comes first, because every program has it.
    files.sort_by_key(|file| !file.path.ends_with("/prelude.ast"));
    let paths: Vec<_> = files
        .iter()
        .map(|file| {
            let name = file.path.strip_prefix(folder).unwrap_or(&file.path);
            let name = name.trim_start_matches('/').trim_end_matches(".ast");
            match name {
                "prelude" => name.to_owned(),
                _ => format!("{package}/{name}"),
            }
        })
        .collect();
    let modules = files.iter().zip(&paths).map(|(file, path)| ModuleText {
        package,
        path,
        text: &file.text,
    });
    let modules = asterion_doc::read(&modules.collect::<Vec<_>>());
    Ok(markdown::page(start, &modules))
}
