//! `asterion new`: a new package (PKG-20).

use std::borrow::Cow;
use std::ffi::OsStr;
use std::fmt::{self, Display, Formatter};
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "templates/app.rs"]
mod app;

use clap::ArgMatches;

use crate::disk;
use crate::packages::manifest::{self, FILE, ManifestError};
use crate::packages::{version, workspace, workspace_edit};

/// What the new package is.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// A program with `main`.
    Program,
    /// A package for other packages, without `main`.
    Library,
    /// A program for a browser (PKG-21).
    Page,
    /// A workspace with an API, a page, and its service (PKG-30).
    App,
}

impl Kind {
    /// The kind that the arguments of `asterion new` ask for (PKG-20).
    pub(crate) fn of(arguments: &ArgMatches) -> Self {
        if arguments.get_flag("library") {
            Self::Library
        } else if arguments.get_flag("page") {
            Self::Page
        } else if arguments.get_flag("app") {
            Self::App
        } else {
            Self::Program
        }
    }
}

/// What `asterion new` is given instead of a name, for a package in the current folder.
const HERE: &str = ".";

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

fn main() {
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
/// the end of this file and the examples in the comments, which `asterion doc` shows. A library
/// works in native programs and in the browser, unless `targets` in its `asterion.toml` says
/// otherwise.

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

const PAGE: &str = r#"/// The page `PACKAGE_NAME`: a list of things to do, which the browser keeps.
///
/// `asterion dev` serves it at an address that it prints, and builds and loads it again after
/// each change. `asterion test` runs the test at the end of this file without a browser, and
/// `asterion build` writes the page into the folder `dist`. With a file `index.html` next to
/// `asterion.toml`, it has a title and styles of its own.

import std/encoding (Codec)
import std/web/page (
  PageRoute,
  State,
  View,
  checkbox,
  each,
  field,
  form,
  h1,
  li,
  route,
  state,
  stored,
  submit,
  text,
  ul,
)
import std/web/page/browser
import std/web/page/visit

type Task = { title: String, is_done: Bool } deriving (Eq, Codec)

/// The list, and the form that adds a task.
fn tasks_page() -> Unit does View {
  let tasks: State[Array[Task]] = stored("tasks", [])
  let title = state("")
  let add = fn() {
    let task = Task { title: title.get(), is_done: false }
    tasks.update(fn(old) old.push(task))
    title.set("")
  }

  h1 { text("Things to do") }
  form(add) {
    field("New task", title)
    submit("Add", disabled: title.get().is_empty())
  }
  ul {
    each(0..tasks.get().len(), fn(at) at, fn(at) {
      let is_done = tasks.piece(
        fn(tasks) tasks[at].is_done,
        fn(tasks, is_done) tasks.set(at, { ..tasks[at], is_done }),
      )
      li { checkbox(tasks.get()[at].title, is_done) }
    })
  }
}

/// The pages of the app, each with its address.
fn app() -> Array[PageRoute] { [route("/", tasks_page)] }

fn main() { browser.run(app()) }

test "Enter adds a task, and a click ticks it" {
  visit.without_calls {
    let page = visit.open(app()).type_into("New task", "Buy tea").press("Enter")
    assert(page.shows("Buy tea") && !page.html().contains("checked"))
    assert(page.click("Buy tea").html().contains("checked"))
  }
}
"#;

/// What `asterion build` writes, which is made again from the code (PKG-19).
const IGNORED: &str = "dist/\n";

/// Why no package was made.
enum NewError {
    /// The name that was given is not the name of a package (PKG-02).
    Name(ManifestError, Option<String>),
    /// The name of the current folder is not the name of a package.
    FolderName(ManifestError, Option<String>),
    /// The new folder is there already.
    Exists(String),
    /// The current folder has an `asterion.toml`.
    Package,
    /// The current folder has the `asterion.toml` of a workspace.
    Workspace,
    /// The current folder has no name, as `/`, or one that is not Unicode.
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
                    "{error}; `asterion new .` uses the name of the folder, so rename it"
                )?;
                match suggestion {
                    Some(name) => write!(f, ", for example to `{name}`"),
                    None => Ok(()),
                }
            }
            Self::Exists(name) => write!(
                f,
                "`{name}` exists already: choose another name, or use `asterion new .` in that \
                 folder"
            ),
            Self::Package => write!(
                f,
                "this folder has an `{FILE}` already, so it is a package already"
            ),
            Self::Workspace => write!(
                f,
                "this folder is a workspace: `asterion new <name>` makes a package in it"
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

/// `asterion new <name>`: makes the folder `name` with a new package in it, or with `.` a package in
/// the current folder.
pub(crate) fn new(
    name: &str,
    kind: Kind,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    if name == HERE {
        return here(kind, out, err);
    }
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
    make(folder, name, kind, Some(name), out)
}

/// Makes a new package in the current folder, and keeps the files there.
fn here(kind: Kind, out: &mut impl Write, err: &mut impl Write) -> io::Result<ExitCode> {
    let folder = disk::current_folder()?;
    if disk::exists(&folder.join(FILE))? {
        let error = match workspace::at(&folder) {
            Ok(Some(_)) => NewError::Workspace,
            Ok(None) | Err(_) => NewError::Package,
        };
        return refuse(&error, err);
    }
    let Some(name) = folder.file_name().and_then(|name| name.to_str()) else {
        return refuse(&NewError::NoFolderName, err);
    };
    if let Err(error) = manifest::check_name(name) {
        return refuse(&NewError::FolderName(error, suggestion(name)), err);
    }
    make(&folder, name, kind, None, out)
}

/// Makes the package `name` in `folder`. `shown` is the folder as the user named it, if it is not
/// the current one.
fn make(
    folder: &Path,
    name: &str,
    kind: Kind,
    shown: Option<&str>,
    out: &mut impl Write,
) -> io::Result<ExitCode> {
    write(folder, &files(name, kind), shown, out)?;
    // An app is a workspace of its own.
    if !matches!(kind, Kind::App) {
        workspace_edit::add(folder)?;
    }
    next(kind, shown, out)?;
    Ok(ExitCode::SUCCESS)
}

fn refuse(error: &NewError, err: &mut impl Write) -> io::Result<ExitCode> {
    writeln!(err, "{error}")?;
    Ok(ExitCode::FAILURE)
}

/// The table `[package]` of a new package, which is for this version of `asterion` (PKG-33).
fn package_table(name: &str) -> String {
    let asterion = version::of_asterion().finished().shortest();
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nasterion = \"{asterion}\"\n")
}

/// The files of a new package called `name`, in the order in which they are written.
fn files(name: &str, kind: Kind) -> Vec<File> {
    // A program is for `native` and a library for both targets without the key (PKG-03).
    let (targets, path, template) = match kind {
        Kind::Program => ("", "src/main.ast", MAIN),
        Kind::Library => ("", "src/lib.ast", LIBRARY),
        Kind::Page => ("targets = [\"browser\"]\n", "src/main.ast", PAGE),
        Kind::App => return app::files(name),
    };
    let manifest = format!("{}{targets}", package_table(name));
    vec![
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
    ]
}

/// The text of a file as `asterion fmt` writes it: the order of the imports depends on the name.
fn tidy(file: &File) -> Cow<'_, str> {
    let is_code = Path::new(&file.path).extension() == Some(OsStr::new("ast"));
    let formatted = is_code.then(|| asterion_fmt::format(&file.text).ok());
    formatted
        .flatten()
        .map_or(Cow::Borrowed(&file.text), Cow::Owned)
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
        let text = tidy(file);
        let was_written = disk::write_new(folder, &file.path, text.as_bytes())?;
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
