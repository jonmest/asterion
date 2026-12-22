//! `asterion new` and `asterion init`: a new package (PKG-20).

use std::fmt::{self, Display, Formatter};
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "templates/app.rs"]
mod app;

use clap::ArgMatches;

use crate::disk;
use crate::packages::manifest::{self, FILE, ManifestError};
use crate::packages::workspace_edit;

/// What the new package is.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// A program with `main`.
    Program,
    /// A package for other packages, without `main`.
    Library,
    /// A program for a browser, with its foreign code (PKG-21).
    Page,
    /// A workspace with an API, a page, and its service (PKG-30).
    App,
}

impl Kind {
    /// The kind that the arguments of `asterion new` or `asterion init` ask for (PKG-20).
    pub(crate) fn of(arguments: &ArgMatches) -> Self {
        // `asterion init` has no `--app`.
        let is_given = |flag| matches!(arguments.try_get_one(flag), Ok(Some(true)));
        if is_given("library") {
            Self::Library
        } else if is_given("page") {
            Self::Page
        } else if is_given("app") {
            Self::App
        } else {
            Self::Program
        }
    }
}

/// Where the text of a template has the name of the package.
const NAME: &str = "PACKAGE_NAME";

const MAIN: &str = "/// The program `PACKAGE_NAME`.
///
/// `asterion run` runs `main`, and `asterion test` runs the tests at the end of this file.
/// `asterion build` writes it as one executable file into the folder `dist`.

/// The greeting for `name`.
fn greeting(name: String) -> String {
  \"Hello, ${name}!\"
}

fn main() -> Unit does Console {
  print_line(greeting(\"world\"))
}

test \"the greeting names who it greets\" {
  assert(greeting(\"Anna\") == \"Hello, Anna!\")
}
";

const LIBRARY: &str = "/// The library `PACKAGE_NAME`.
///
/// Another package lists it under `[dependencies]` in its `asterion.toml`, with the path to
/// this folder, and then uses it with `import PACKAGE_NAME`. `asterion test` runs the tests at
/// the end of this file and the examples in the comments, which `asterion doc` shows. A library works in native programs and in the browser, unless `targets`
/// in its `asterion.toml` says otherwise.

/// The greeting for `name`.
///
/// ```ml
/// import PACKAGE_NAME
///
/// assert(PACKAGE_NAME.greeting(\"Anna\") == \"Hello, Anna!\")
/// ```
pub fn greeting(name: String) -> String {
  \"Hello, ${name}!\"
}

test \"nobody has a name\" {
  assert(greeting(\"\") == \"Hello, !\")
}
";

const PAGE: &str = "/// The page `PACKAGE_NAME`.
///
/// `asterion dev` serves it at an address that it prints, and builds and loads it again after
/// each change. `asterion test` runs the tests at the end of this file with Node, and
/// `asterion build` writes the page into the folder `dist`.
///
/// This page puts its text and its button on the page through `src/page.js`. Part 8 of
/// `docs/1-language.md` in the repository of Asterion writes pages with the library `ui` instead,
/// and says what the `asterion.toml` of a package needs for it.

import std/async with Async
import std/foreign with IO

extern \"js\" from \"./page.js\" {
  /// Puts `text` on the page, in place of the text that was there.
  fn show(text: String) -> Unit does IO
  /// Waits until someone clicks the button of the page.
  fn next_click() -> Unit does IO, Async
}

/// What the page says after `clicks` clicks.
fn message(clicks: i32) -> String {
  match clicks {
    0 => \"Hello! Nobody has clicked yet.\"
    1 => \"One click.\"
    _ => \"${clicks} clicks.\"
  }
}

fn main() -> Unit does IO, Async {
  let mut clicks = 0
  show(message(clicks))
  while true {
    next_click()
    clicks = clicks + 1
    show(message(clicks))
  }
}

test \"the page counts the clicks\" {
  assert(message(0) == \"Hello! Nobody has clicked yet.\")
  assert(message(1) == \"One click.\")
  assert(message(3) == \"3 clicks.\")
}
";

/// The foreign code of a page. It touches the page only when `main` calls it, so a test can
/// load it without a browser.
pub(super) const PAGE_JS: &str = "// The foreign code of the page: the functions that `extern \"js\"` in `main.ast` declares.

let text = null;
let button = null;

// Makes the text and the button, the first time that the program needs them.
const parts = () => {
  if (text === null) {
    text = document.createElement(\"p\");
    button = document.createElement(\"button\");
    button.textContent = \"Click\";
    document.body.append(text, button);
  }
  return { text, button };
};

export const show = (words) => {
  parts().text.textContent = words;
};

export const next_click = () =>
  new Promise((resolve) => parts().button.addEventListener(\"click\", () => resolve(), { once: true }));
";

/// What `asterion build` writes, which is made again from the code (PKG-19).
const IGNORED: &str = "dist/\n";

/// Why no package was made.
enum NewError {
    /// The name given to `asterion new` is not the name of a package (PKG-02).
    Name(ManifestError, Option<String>),
    /// The name of the folder of `asterion init` is not the name of a package.
    FolderName(ManifestError, Option<String>),
    /// The folder of `asterion new` is there already.
    Exists(String),
    /// The folder of `asterion init` has an `asterion.toml`.
    Package,
    /// The folder of `asterion init` has no name, as `/`, or one that is not Unicode.
    NoFolderName,
}

impl Display for NewError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(error, suggestion) => {
                write!(f, "{error}")?;
                match suggestion {
                    Some(name) => write!(f, "; `{name}` would be one"),
                    None => Ok(()),
                }
            }
            Self::FolderName(error, suggestion) => {
                write!(
                    f,
                    "{error}; `asterion init` uses the name of the folder, so rename it"
                )?;
                match suggestion {
                    Some(name) => write!(f, ", for example to `{name}`"),
                    None => Ok(()),
                }
            }
            Self::Exists(name) => write!(
                f,
                "`{name}` exists already: choose another name, or use `asterion init` in that \
                 folder"
            ),
            Self::Package => write!(
                f,
                "this folder has an `{FILE}` already, so it is a package already"
            ),
            Self::NoFolderName => write!(
                f,
                "this folder has no name that a package could have: use `asterion new <name>`"
            ),
        }
    }
}

/// A file of the new package.
pub(super) struct File {
    /// The path from the folder of the package, with `/`.
    pub(super) path: String,
    /// What the file says.
    pub(super) text: String,
}

/// `asterion new <name>`: makes the folder `name` with a new package in it.
pub(crate) fn new(
    name: &str,
    kind: Kind,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    if let Err(error) = manifest::check_name(name) {
        return refuse(&NewError::Name(error, suggestion(name)), err);
    }
    let folder = Path::new(name);
    match disk::create_new_folder(folder) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return refuse(&NewError::Exists(name.to_owned()), err);
        }
        Err(error) => return Err(error),
    }
    if matches!(kind, Kind::App) {
        write(folder, &app::files(name), Some(name), out)?;
        next(kind, Some(name), out)?;
        return Ok(ExitCode::SUCCESS);
    }
    write(folder, &files(name, kind), Some(name), out)?;
    workspace_edit::add(folder)?;
    next(kind, Some(name), out)?;
    Ok(ExitCode::SUCCESS)
}

/// `asterion init`: makes a new package in the current folder, and keeps the files there.
pub(crate) fn init(kind: Kind, out: &mut impl Write, err: &mut impl Write) -> io::Result<ExitCode> {
    let folder = disk::current_folder()?;
    if disk::exists(&folder.join(FILE))? {
        return refuse(&NewError::Package, err);
    }
    let Some(name) = folder.file_name().and_then(|name| name.to_str()) else {
        return refuse(&NewError::NoFolderName, err);
    };
    if let Err(error) = manifest::check_name(name) {
        return refuse(&NewError::FolderName(error, suggestion(name)), err);
    }
    write(&folder, &files(name, kind), None, out)?;
    workspace_edit::add(&folder)?;
    next(kind, None, out)?;
    Ok(ExitCode::SUCCESS)
}

fn refuse(error: &NewError, err: &mut impl Write) -> io::Result<ExitCode> {
    writeln!(err, "{error}")?;
    Ok(ExitCode::FAILURE)
}

/// The files of a new package called `name`, in the order in which they are written.
fn files(name: &str, kind: Kind) -> Vec<File> {
    // A program is for `native` and a library for both targets without the key (PKG-03).
    let targets = match kind {
        Kind::Program | Kind::Library | Kind::App => "",
        Kind::Page => "targets = [\"browser\"]\n",
    };
    let manifest = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n{targets}");
    let (path, template) = match kind {
        Kind::Program => ("src/main.ast", MAIN),
        Kind::Library => ("src/lib.ast", LIBRARY),
        Kind::Page => ("src/main.ast", PAGE),
        Kind::App => ("", ""),
    };
    let mut files = vec![
        File {
            path: FILE.to_owned(),
            text: manifest,
        },
        File {
            path: path.to_owned(),
            text: template.replace(NAME, name),
        },
        File {
            path: ".gitignore".to_owned(),
            text: IGNORED.to_owned(),
        },
    ];
    if let Kind::Page = kind {
        files.insert(
            2,
            File {
                path: "src/page.js".to_owned(),
                text: PAGE_JS.to_owned(),
            },
        );
    }
    files
}

/// Writes the files that are not there yet into `folder`, and says which it wrote and which it
/// kept. `shown` is the folder as the user named it, if it is not the current one.
fn write(
    folder: &Path,
    files: &[File],
    shown: Option<&str>,
    out: &mut impl Write,
) -> io::Result<()> {
    for file in files {
        let was_written = disk::write_new(folder, &file.path, file.text.as_bytes())?;
        let what = if was_written { "wrote" } else { "kept" };
        match shown {
            Some(shown) => writeln!(out, "{what} {shown}/{}", file.path)?,
            None => writeln!(out, "{what} {}", file.path)?,
        }
    }
    Ok(())
}

/// Says which commands to try next, for the folder `shown`.
fn next(kind: Kind, shown: Option<&str>, out: &mut impl Write) -> io::Result<()> {
    let commands: &[&str] = match kind {
        Kind::Program => &["run", "test", "build"],
        Kind::Library => &["test"],
        Kind::Page | Kind::App => &["dev", "test", "build"],
    };
    writeln!(out, "\ntry:")?;
    for command in commands {
        match shown {
            Some(shown) => writeln!(out, "  asterion {command} {shown}")?,
            None => writeln!(out, "  asterion {command}")?,
        }
    }
    Ok(())
}

/// A name of a package like `name`, with small letters, and `_` for what a name cannot have, if
/// that makes one.
fn suggestion(name: &str) -> Option<String> {
    let mut suggested: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if asterion_compile::is_keyword(&suggested) {
        suggested.push('_');
    }
    let is_name = manifest::check_name(&suggested).is_ok();
    (is_name && suggested != name).then_some(suggested)
}

#[cfg(test)]
mod tests {
    use super::suggestion;

    // [PKG-20], [PKG-02]
    #[test]
    fn a_suggestion_is_a_name() {
        assert_eq!(suggestion("my-app").as_deref(), Some("my_app"));
        assert_eq!(suggestion("My App").as_deref(), Some("my_app"));
        assert_eq!(suggestion("2048"), None);
        assert_eq!(suggestion("std"), None);
        assert_eq!(suggestion("hello"), None);
        assert_eq!(suggestion("match").as_deref(), Some("match_"));
        assert_eq!(suggestion("Match").as_deref(), Some("match_"));
        assert_eq!(suggestion("Type").as_deref(), Some("type"));
    }
}
