//! Finds out that the files of a program changed, by comparing when each was changed last and its
//! size (CMD-02, CMD-08, PKG-22). There is no watcher of the system: listing a hundred files
//! and reading their stamps takes less than a millisecond, so it is done many times a second.

use std::mem;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::disk::{self, Stamp};
use crate::packages::manifest;
use crate::packages::search;
use crate::tools::watch::clock::Moment;

/// How often the files are compared.
const LOOK: Duration = Duration::from_millis(50);

/// How long all files have to stay the same after a change. This can be short, as `already` finds what
/// is saved later.
const QUIET: Duration = Duration::from_millis(20);

/// How long they have to stay the same if one that changed is empty now: whoever writes a file often empties it
/// first, and what comes next can take a moment on a busy machine.
const QUIET_AFTER_EMPTY: Duration = Duration::from_secs(1);

/// Whether the files directly in the folder of a package are watched too, such as `index.html`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Directly {
    Watched,
    /// They are not, as a service can keep its data there.
    Left,
}

/// The files of some packages, and what they were like when they were last looked at.
pub(crate) struct Watched {
    packages: Vec<PathBuf>,
    directly: Directly,
    /// The folders of the packages that these are made of, which can change.
    folders: Vec<PathBuf>,
    seen: Vec<Seen>,
    /// The files that changed. This is said once all files stay the same for one look, as an
    /// editor can write a file in several steps.
    changed: Vec<PathBuf>,
    /// When the last change was seen.
    last: Moment,
}

/// A file, and its stamp when it was last looked at.
#[derive(PartialEq, Eq)]
struct Seen {
    path: PathBuf,
    /// `None` if it could not be read, as while an editor replaces it.
    stamp: Option<Stamp>,
}

impl Watched {
    /// Starts to watch some packages and those that they use.
    pub(crate) fn new(packages: Vec<PathBuf>, directly: Directly) -> Self {
        let mut watched = Self {
            packages,
            directly,
            folders: Vec::new(),
            seen: Vec::new(),
            changed: Vec::new(),
            last: Moment::now(),
        };
        watched.find_packages();
        watched
    }

    /// Looks for the packages again, after a build, as their list can change with
    /// `asterion.toml`.
    pub(crate) fn find_packages(&mut self) {
        let mut folders = Vec::new();
        for package in &self.packages {
            // A broken `asterion.toml` keeps the packages that were found before, or at first only
            // the ones that were asked for.
            let Ok(found) = search::find(package) else {
                if self.folders.is_empty() {
                    self.folders.clone_from(&self.packages);
                    self.seen = self.look();
                }
                return;
            };
            let cache = disk::cache();
            // A package from Git does not change: another commit is another folder.
            let is_fetched = |folder: &PathBuf| {
                let mut fetched = found.fetched.iter();
                fetched.any(|package| folder.starts_with(&package.checkout))
                    || cache
                        .as_ref()
                        .is_some_and(|cache| folder.starts_with(cache))
            };
            let found = found.found.into_iter().map(|package| package.folder);
            folders.extend(found.filter(|folder| !is_fetched(folder)));
        }
        if folders == self.folders {
            return;
        }
        self.folders = folders;
        self.seen = self.look();
    }

    /// The files that were added, removed, or changed since the last call that gave some, once
    /// nothing changes any more.
    pub(crate) fn settled(&mut self) -> Option<Vec<PathBuf>> {
        let now = self.look();
        let changed = different(&self.seen, &now);
        self.seen = now;
        if changed.is_empty() {
            if self.is_half_written() {
                return None;
            }
            let changed = mem::take(&mut self.changed);
            return (!changed.is_empty()).then_some(changed);
        }
        self.last = Moment::now();
        self.changed.extend(changed);
        self.changed.sort();
        self.changed.dedup();
        None
    }

    /// Whether a file that changed is empty, and was so only for a moment.
    fn is_half_written(&self) -> bool {
        let mut empty = self.seen.iter().filter(|seen| {
            let is_empty = seen.stamp.is_some_and(Stamp::is_of_nothing);
            is_empty && self.changed.contains(&seen.path)
        });
        empty.next().is_some() && self.last.passed() < QUIET_AFTER_EMPTY
    }

    /// How long to wait before `settled` is asked again.
    pub(crate) fn pause(&self) -> Duration {
        if self.changed.is_empty() { LOOK } else { QUIET }
    }

    /// What `settled` gives, but if something changed already, this waits until all of it has.
    pub(crate) fn already(&mut self) -> Option<Vec<PathBuf>> {
        loop {
            let settled = self.settled();
            if settled.is_some() || self.changed.is_empty() {
                return settled;
            }
            thread::sleep(self.pause());
        }
    }

    /// The files and their stamps now.
    fn look(&self) -> Vec<Seen> {
        let mut paths = files(&self.folders);
        if self.directly == Directly::Watched {
            paths.extend(
                self.packages
                    .iter()
                    .flat_map(|package| files_directly_in(package)),
            );
        }
        paths.sort();
        paths.dedup();
        let seen = paths.into_iter().map(|path| Seen {
            stamp: disk::stamp(&path).ok(),
            path,
        });
        seen.collect()
    }
}

/// The paths of what is in only one of the two, or not the same in both.
fn different(before: &[Seen], now: &[Seen]) -> Vec<PathBuf> {
    if before == now {
        return Vec::new();
    }
    let only_in = |these: &[Seen], others: &[Seen]| {
        let missing = these.iter().filter(|seen| !others.contains(seen));
        missing.map(|seen| seen.path.clone()).collect::<Vec<_>>()
    };
    [only_in(before, now), only_in(now, before)].concat()
}

/// The files directly in the folder of `package` that are watched.
fn files_directly_in(package: &Path) -> Vec<PathBuf> {
    let mut found = disk::files_in(package).unwrap_or_default();
    found.retain(|path| is_seen(path, package));
    found
}

/// The files to watch in every package: `asterion.toml`, and those in `src` and `tests`. A folder
/// that has none of these has its modules directly in it, and a package can be a single file.
fn files(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for folder in folders {
        let (manifest, source) = (folder.join(manifest::FILE), folder.join("src"));
        if !disk::is_file(&manifest) && !disk::is_folder(&source) {
            found.extend(disk::source_files(folder).unwrap_or_default());
            continue;
        }
        found.push(manifest);
        for inside in [source, folder.join("tests")] {
            let files = disk::all_files(&inside).unwrap_or_default();
            found.extend(files.into_iter().filter(|path| is_seen(path, &inside)));
        }
    }
    found
}

/// Whether the file at `path` inside `folder` is one to watch: not hidden, as the files that an
/// editor keeps for itself, and not a copy that it leaves, as `main.ast~`.
fn is_seen(path: &Path, folder: &Path) -> bool {
    let inside = path.strip_prefix(folder).unwrap_or(path);
    let mut parts = inside.iter();
    let is_hidden = parts.any(|part| part.as_encoded_bytes().starts_with(b"."));
    let is_copy = path.as_os_str().as_encoded_bytes().ends_with(b"~");
    !is_hidden && !is_copy
}

/// Such as `src/cart.ast`, or `src/cart.ast and 2 more`.
pub(crate) fn named(files: &[PathBuf]) -> String {
    let shown = |path: &Path| {
        let here = path.strip_prefix(".").unwrap_or(path);
        here.display().to_string()
    };
    match files {
        [] => String::new(),
        [only] => shown(only),
        [first, second] => format!("{} and {}", shown(first), shown(second)),
        [first, others @ ..] => format!("{} and {} more", shown(first), others.len()),
    }
}
