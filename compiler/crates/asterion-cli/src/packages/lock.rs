//! `asterion.lock`, which says exactly what each package from Git consists of (PKG-08).

use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter, Write as _};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use toml::{Table, Value, de};

use crate::disk;
use crate::packages::manifest::{self, Commit};
use crate::packages::version::Version;

/// The name of the file.
pub(crate) const FILE: &str = "asterion.lock";

/// A package that was fetched.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Fetched {
    pub(crate) name: String,
    pub(crate) commit: Commit,
    /// The Git tag of its version, if it was chosen by version (PKG-15).
    pub(crate) tag: Option<String>,
    /// The folder with the files of the commit.
    pub(crate) checkout: PathBuf,
    /// The folder of the package in it.
    pub(crate) folder: PathBuf,
    pub(crate) version: Version,
}

/// What the file says about one package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) name: String,
    /// The version that the package had at the commit.
    pub(crate) version: Option<String>,
    pub(crate) commit: Commit,
    /// The Git tag of the version, if the package was chosen by version (PKG-15).
    pub(crate) tag: Option<String>,
    /// The hash of all files of the commit.
    pub(crate) sha256: String,
}

/// What to do with what the file already says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// A build: packages that the file does not have are added, and nothing else changes.
    Keep,
    /// `asterion update`: the file is written anew from the `asterion.toml` files.
    Renew,
    /// A comparison of two states of a package: the file is neither read nor written.
    Leave,
}

/// Why the packages do not fit the file.
#[derive(Debug)]
pub(crate) enum LockError {
    Disk {
        path: PathBuf,
        error: io::Error,
    },
    /// The file is not what `asterion` writes.
    Syntax {
        path: PathBuf,
        problem: String,
    },
    /// `asterion.toml` names another commit than the file.
    Moved(String),
    /// The files of a package are not those that the file was written for.
    Content {
        name: String,
        checkout: PathBuf,
    },
    /// The version of a package is not the one that the file was written for.
    Version {
        name: String,
        locked: Option<String>,
        actual: String,
    },
    /// Two files of a package have paths that differ only in upper and lower case.
    CaseClash {
        name: String,
        first: String,
        second: String,
    },
}

impl Display for LockError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disk { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Syntax { path, problem } => {
                write!(f, "{}: {}", path.display(), problem.trim_end())
            }
            Self::Moved(name) => write!(
                f,
                "`asterion.toml` and `{FILE}` name different commits for `{name}`. To use the \
                 one from `asterion.toml`, run `asterion update`"
            ),
            Self::Content { name, checkout } => write!(
                f,
                "the files of `{name}` are not those that `{FILE}` was written for. The folder \
                 {} was changed: delete it and build again",
                checkout.display()
            ),
            Self::Version {
                name,
                locked,
                actual,
            } => match locked {
                Some(version) => write!(
                    f,
                    "`{FILE}` says `{name}` has version {version}, but its `asterion.toml` says \
                     {actual}. Run `asterion update` to write it anew"
                ),
                None => write!(
                    f,
                    "`{FILE}` says `{name}` has no version, but its `asterion.toml` says \
                     {actual}. Run `asterion update` to write it anew"
                ),
            },
            Self::CaseClash {
                name,
                first,
                second,
            } => write!(
                f,
                "the package `{name}` has the files `{first}` and `{second}`, whose names differ \
                 only in upper and lower case: not every system can hold both"
            ),
        }
    }
}

/// Compares the packages that were fetched for the program in `folder` with its `asterion.lock`,
/// and writes the file if it has to change.
pub(crate) fn check(folder: &Path, fetched: &[Fetched], mode: Mode) -> Result<(), LockError> {
    let path = folder.join(FILE);
    let failed = |error| LockError::Disk {
        path: path.clone(),
        error,
    };
    let before = read(&path)?;
    let mut entries = match mode {
        Mode::Keep => before.clone().unwrap_or_default(),
        Mode::Renew => Vec::new(),
        Mode::Leave => return Ok(()),
    };
    let mut fetched = fetched.to_vec();
    fetched.sort();
    // One package can ask for a version and another one for the commit of it.
    fetched.dedup_by(|other, kept| {
        let is_same = other.name == kept.name && other.commit == kept.commit;
        if is_same && kept.tag.is_none() {
            kept.tag = other.tag.take();
        }
        is_same
    });
    for package in fetched {
        let sha256 = hash_of_folder(&package.checkout, &package.name, &path)?;
        let version = package.version.to_string();
        match entries.iter().find(|entry| entry.name == package.name) {
            Some(entry) if entry.commit != package.commit => {
                return Err(LockError::Moved(package.name));
            }
            Some(entry) if entry.sha256 != sha256 => {
                return Err(LockError::Content {
                    name: package.name,
                    checkout: package.checkout,
                });
            }
            Some(entry) if entry.version.as_deref() != Some(version.as_str()) => {
                return Err(LockError::Version {
                    name: package.name,
                    locked: entry.version.clone(),
                    actual: version,
                });
            }
            Some(_) => {}
            None => entries.push(Entry {
                name: package.name,
                version: Some(version),
                commit: package.commit,
                tag: package.tag,
                sha256,
            }),
        }
    }
    entries.sort_by(|one, other| one.name.cmp(&other.name));
    // A program without packages from Git has no file.
    if before.as_ref() != Some(&entries) && !(before.is_none() && entries.is_empty()) {
        let text = written(&entries);
        disk::replace(&path, &text).map_err(failed)?;
    }
    Ok(())
}

/// Whether two commits are in the same repository at the same commit, whatever their `folder`.
fn same_commit(one: &Commit, other: &Commit) -> bool {
    one.url == other.url && one.id == other.id
}

/// Compares the files of a checkout with what the file says about this commit, if it has an entry
/// for it (PKG-08).
pub(crate) fn check_checkout(
    folder: &Path,
    entries: &[Entry],
    commit: &Commit,
    checkout: &Path,
) -> Result<(), LockError> {
    let has_commit = |entry: &Entry| same_commit(&entry.commit, commit);
    let Some(first) = entries.iter().find(|entry| has_commit(entry)) else {
        return Ok(());
    };
    let sha256 = hash_of_folder(checkout, &first.name, &folder.join(FILE))?;
    for entry in entries {
        if same_commit(&entry.commit, commit) && entry.sha256 != sha256 {
            return Err(LockError::Content {
                name: entry.name.clone(),
                checkout: checkout.to_owned(),
            });
        }
    }
    Ok(())
}

/// What the `asterion.lock` of the program in `folder` says. Nothing if there is none.
pub(crate) fn entries(folder: &Path) -> Result<Vec<Entry>, LockError> {
    Ok(read(&folder.join(FILE))?.unwrap_or_default())
}

/// Reads the file. `None` if there is none.
fn read(path: &Path) -> Result<Option<Vec<Entry>>, LockError> {
    let failed = |error| LockError::Disk {
        path: path.to_owned(),
        error,
    };
    let wrong = |problem: String| LockError::Syntax {
        path: path.to_owned(),
        problem,
    };
    let bytes = match disk::read(path) {
        Ok(bytes) => bytes,
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(None);
        }
        Err(error) => return Err(failed(error)),
    };
    let text = String::from_utf8(bytes)
        .map_err(|error| failed(io::Error::new(ErrorKind::InvalidData, error)))?;
    let table: Table = text
        .parse()
        .map_err(|error: de::Error| wrong(error.to_string()))?;
    let packages = match table.get("package") {
        Some(Value::Array(packages)) => packages.as_slice(),
        Some(_) => return Err(wrong("`package` is not a list".to_owned())),
        None => &[],
    };
    let entries = packages.iter().map(|package| entry(package, path));
    entries.collect::<Result<_, _>>().map(Some)
}

/// One package of the file. What it says about the commit is used like the words of an
/// `asterion.toml`, so it has to be what such a file can say (PKG-13).
fn entry(package: &Value, path: &Path) -> Result<Entry, LockError> {
    let wrong = |problem: String| LockError::Syntax {
        path: path.to_owned(),
        problem,
    };
    let text = |key: &str| match package.get(key) {
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) | None => None,
    };
    let missing = |key: &str| wrong(format!("a package has no `{key}`"));
    let name = text("name").ok_or_else(|| missing("name"))?;
    let commit = Commit {
        url: text("git").ok_or_else(|| missing("git"))?,
        id: text("commit").ok_or_else(|| missing("commit"))?,
        folder: text("path"),
    };
    let folder = commit.folder.as_deref();
    let is_possible = manifest::is_address(&commit.url)
        && manifest::is_commit(&commit.id)
        && folder.is_none_or(manifest::is_inside_repository);
    if !is_possible {
        return Err(wrong(format!(
            "the package `{name}` has a `git`, `commit`, or `path` that no `asterion.toml` can \
             name, so `asterion` did not write this: delete the file, and run the command again"
        )));
    }
    Ok(Entry {
        name,
        version: text("version"),
        commit,
        tag: text("tag"),
        sha256: text("sha256").ok_or_else(|| missing("sha256"))?,
    })
}

/// The text of the file.
fn written(entries: &[Entry]) -> String {
    let mut text = "# Written by `asterion`. It says exactly what each package from Git consists \
                    of.\n# `asterion update` writes it anew.\n"
        .to_owned();
    for entry in entries {
        let mut line = |key: &str, value: &str| {
            writeln!(text, "{key} = {}", quoted(value)).ok();
        };
        line("\n[[package]]\nname", &entry.name);
        if let Some(version) = &entry.version {
            line("version", version);
        }
        line("git", &entry.commit.url);
        if let Some(tag) = &entry.tag {
            line("tag", tag);
        }
        line("commit", &entry.commit.id);
        if let Some(folder) = &entry.commit.folder {
            line("path", folder);
        }
        line("sha256", &entry.sha256);
    }
    text
}

/// Text as TOML writes it.
fn quoted(text: &str) -> String {
    let mut quoted = "\"".to_owned();
    for character in text.chars() {
        match character {
            '"' | '\\' => {
                quoted.push('\\');
                quoted.push(character);
            }
            control if control.is_control() => {
                write!(quoted, "\\u{:04X}", u32::from(control)).ok();
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// The SHA-256 of `bytes`, in hexadecimal.
pub(crate) fn hash(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// The SHA-256 of all files in a folder: the path, the length, and the content of each, in the
/// order of the paths. Two paths that differ only in upper and lower case are an error (PKG-13).
pub(crate) fn hash_of_folder(
    folder: &Path,
    package: &str,
    lock_file: &Path,
) -> Result<String, LockError> {
    let failed = |error| LockError::Disk {
        path: lock_file.to_owned(),
        error,
    };
    let mut files = Vec::new();
    for file in disk::all_files(folder).map_err(failed)? {
        let inside = file.strip_prefix(folder).unwrap_or(&file);
        let parts = inside.iter().map(|part| part.to_string_lossy());
        files.push((parts.collect::<Vec<_>>().join("/"), file));
    }
    // The same on every system, whatever it separates the parts of a path with.
    files.sort();
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for (path, _) in &files {
        let lower = path.to_lowercase();
        if let Some(first) = seen.get(&lower) {
            return Err(LockError::CaseClash {
                name: package.to_owned(),
                first: first.clone(),
                second: path.clone(),
            });
        }
        seen.insert(lower, path.clone());
    }
    let mut all = Sha256::new();
    for (name, file) in files {
        let content = disk::read(&file).map_err(failed)?;
        let length = u64::try_from(content.len()).unwrap_or(u64::MAX);
        all.update(name.as_bytes());
        all.update([0]);
        all.update(length.to_le_bytes());
        all.update(&content);
    }
    Ok(hex(&all.finalize()))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        write!(text, "{byte:02x}").ok();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{hash, quoted};

    #[test]
    fn the_hash_is_sha_256() {
        assert_eq!(
            hash(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn text_is_written_as_toml_reads_it() {
        assert_eq!(quoted("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000A\"");
    }
}
