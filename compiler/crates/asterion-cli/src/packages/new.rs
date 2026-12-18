//! `asterion new` and `asterion init`: a new package (PKG-20).

use std::fmt::{self, Display, Formatter};
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use crate::disk;
use crate::packages::manifest::{self, FILE, ManifestError};

/// What the new package is.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// A program with `main`.
    Program,
    /// A package for other packages, without `main`.
    Library,
}

/// Where the text of a template has the name of the package.
const NAME: &str = "PACKAGE_NAME";

const MAIN: &str = "/// The program `PACKAGE_NAME`.
///
/// `asterion run` runs `main`, and `asterion test` runs the tests at the end of this file.
/// `asterion build` writes the program as JavaScript into the folder `dist`.

import std/console with Console

/// The greeting for `name`.
fn greeting(name: String) -> String {
  \"Hello, ${name}!\"
}

fn main() -> Unit does Console {
  Console.print_line(greeting(\"world\"))
}

test \"the greeting names who it greets\" {
  assert(greeting(\"Anna\") == \"Hello, Anna!\")
}
";

const LIBRARY: &str = "/// The library `PACKAGE_NAME`.
///
/// Another package lists it under `[dependencies]` in its `asterion.toml`, with the path to
/// this folder, and then uses it with `import PACKAGE_NAME`. `asterion test` runs the tests at
/// the end of this file.

/// The greeting for `name`.
pub fn greeting(name: String) -> String {
  \"Hello, ${name}!\"
}

test \"the greeting names who it greets\" {
  assert(greeting(\"Anna\") == \"Hello, Anna!\")
}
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
struct File {
    /// The path from the folder of the package, with `/`.
    path: &'static str,
    text: String,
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
    write(folder, &files(name, kind), Some(name), out)?;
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
    next(kind, None, out)?;
    Ok(ExitCode::SUCCESS)
}

fn refuse(error: &NewError, err: &mut impl Write) -> io::Result<ExitCode> {
    writeln!(err, "{error}")?;
    Ok(ExitCode::FAILURE)
}

/// The files of a new package called `name`, in the order in which they are written.
fn files(name: &str, kind: Kind) -> [File; 3] {
    let manifest = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n");
    let (path, template) = match kind {
        Kind::Program => ("src/main.ast", MAIN),
        Kind::Library => ("src/lib.ast", LIBRARY),
    };
    [
        File {
            path: FILE,
            text: manifest,
        },
        File {
            path,
            text: template.replace(NAME, name),
        },
        File {
            path: ".gitignore",
            text: IGNORED.to_owned(),
        },
    ]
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
        let was_written = disk::write_new(&folder.join(file.path), file.text.as_bytes())?;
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
    let suggested: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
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
    }
}
