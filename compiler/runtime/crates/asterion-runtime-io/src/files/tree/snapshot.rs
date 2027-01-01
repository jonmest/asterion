//! What a watched folder had in it at the last look, and what is different now.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use super::inotify::{Event, Inotify, Links};
use crate::files::facts::Kind;
use crate::files::names;

/// How the names of files start that `Files.save` has not put at their paths yet. Nobody asked for
/// them.
const UNFINISHED: &str = ".asterion-";

/// How something is different: the variants of `ChangeKind`, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Difference {
    Created,
    Changed,
    Removed,
}

/// Something that is different from the last look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Change {
    pub(super) path: String,
    pub(super) what: Difference,
}

/// What tells one state of a file from another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct State {
    kind: Kind,
    disk: u64,
    number: u64,
    size: u64,
    changed: (i64, i64),
}

impl State {
    fn of(found: &Metadata) -> State {
        let kind = Kind::of(found.file_type());
        // A folder has another size and date after each change of a name in it, which is told already.
        let is_folder = kind == Kind::Folder;
        State {
            kind,
            disk: found.dev(),
            number: found.ino(),
            size: if is_folder { 0 } else { found.len() },
            changed: if is_folder {
                (0, 0)
            } else {
                (found.ctime(), found.ctime_nsec())
            },
        }
    }

    /// Whether both are the same folder, whose content is watched already.
    fn is_same_folder(self, other: State) -> bool {
        self.kind == Kind::Folder && self == other
    }
}

/// A folder that is watched, or a file in one.
pub(super) struct Snapshot {
    root: String,
    /// What the system calls the folder that is watched, which is the root or that of the file, so that another
    /// folder in its place is noticed.
    number: u64,
    /// If the root is a file, its folder is watched, because most programs replace a file with
    /// another one.
    file: Option<String>,
    leave_out: Vec<String>,
    states: BTreeMap<String, State>,
    folders: BTreeMap<i32, String>,
    is_over: bool,
}

/// The path that a text stands for. Those here come from paths, so each one stands for one.
fn path_of(text: &str) -> PathBuf {
    names::path(text).unwrap_or_default()
}

fn state_at(path: &str) -> Option<State> {
    let found = fs::symlink_metadata(path_of(path)).ok()?;
    Some(State::of(&found))
}

impl Snapshot {
    /// Looks at what is at `root`, and asks for its changes.
    pub(super) fn new(
        inotify: &Inotify,
        root: &str,
        leave_out: Vec<String>,
    ) -> io::Result<Snapshot> {
        let path = path_of(root);
        let found = fs::metadata(&path)?;
        let is_folder = found.is_dir();
        let name = path.file_name().map(names::text);
        let mut snapshot = Snapshot {
            root: root.to_owned(),
            number: found.ino(),
            file: if is_folder { None } else { name },
            leave_out,
            states: BTreeMap::new(),
            folders: BTreeMap::new(),
            is_over: false,
        };
        if is_folder {
            let number = inotify.add(&path, Links::Followed)?;
            snapshot.folders.insert(number, root.to_owned());
            for path in snapshot.inside(root)? {
                snapshot.add(inotify, path, &mut Vec::new())?;
            }
        } else {
            let parent = path.parent().filter(|parent| *parent != PathBuf::new());
            let parent = parent.map_or_else(|| PathBuf::from("."), PathBuf::from);
            let number = inotify.add(&parent, Links::Followed)?;
            snapshot.number = fs::metadata(&parent)?.ino();
            let parent = names::text(parent.as_os_str());
            snapshot.folders.insert(number, parent);
            if let Some(state) = state_at(root) {
                snapshot.states.insert(root.to_owned(), state);
            }
        }
        Ok(snapshot)
    }

    pub(super) fn root(&self) -> &str {
        &self.root
    }

    /// Whether nothing is left to watch.
    pub(super) fn is_over(&self) -> bool {
        self.is_over
    }

    fn is_left_out_text(&self, name: &str) -> bool {
        name.starts_with(UNFINISHED) || names::fits_one(name, &self.leave_out)
    }

    /// The paths of what is directly in a folder.
    fn inside(&self, folder: &str) -> io::Result<Vec<String>> {
        let mut paths = Vec::new();
        for entry in fs::read_dir(path_of(folder))? {
            let name = entry?.file_name();
            if !self.is_left_out(&name) {
                paths.push(names::within_os(folder, &name));
            }
        }
        Ok(paths)
    }

    /// The same for a name that is not text yet.
    fn is_left_out(&self, name: &OsStr) -> bool {
        if name.as_bytes().starts_with(UNFINISHED.as_bytes()) {
            return true;
        }
        !self.leave_out.is_empty() && names::fits_one(&names::text(name), &self.leave_out)
    }

    /// Notes something that was not there, with everything in it. A folder that cannot be read has
    /// nothing in it for this program. Only a limit of the system is a failure.
    fn add(
        &mut self,
        inotify: &Inotify,
        path: String,
        changes: &mut Vec<Change>,
    ) -> io::Result<()> {
        let mut left = vec![path];
        while let Some(path) = left.pop() {
            let Some(state) = state_at(&path) else {
                continue;
            };
            if self.states.insert(path.clone(), state).is_none() {
                changes.push(Change {
                    path: path.clone(),
                    what: Difference::Created,
                });
            }
            if state.kind != Kind::Folder {
                continue;
            }
            // The folder is watched before it is read, so that nothing gets lost in between.
            match inotify.add(&path_of(&path), Links::Refused) {
                Ok(number) => {
                    self.folders.insert(number, path.clone());
                    left.extend(self.inside(&path).unwrap_or_default());
                }
                Err(error) if error.raw_os_error() == Some(libc::ENOSPC) => return Err(error),
                Err(_) => {}
            }
        }
        Ok(())
    }

    /// Forgets something with everything in it.
    fn forget(&mut self, inotify: &Inotify, path: &str, changes: &mut Vec<Change>) {
        let below = format!("{path}/");
        let is_part = |other: &str| other == path || other.starts_with(&below);
        self.folders.retain(|number, folder| {
            let is_kept = !is_part(folder);
            if !is_kept {
                inotify.remove(*number);
            }
            is_kept
        });
        let gone: Vec<String> = self
            .states
            .keys()
            .filter(|other| is_part(other))
            .cloned()
            .collect();
        for path in gone {
            self.states.remove(&path);
            changes.push(Change {
                path,
                what: Difference::Removed,
            });
        }
    }

    /// What is different after these events, in the order of the paths, each path once.
    pub(super) fn changes(
        &mut self,
        inotify: &Inotify,
        events: &[Event],
    ) -> io::Result<Vec<Change>> {
        let mut touched = BTreeSet::new();
        let mut written = BTreeSet::new();
        if self.file.is_some() && self.look_at_folder(inotify)? {
            touched.insert(self.root.clone());
        }
        for event in events {
            if event.is_overflow() {
                touched.extend(self.states.keys().cloned());
                touched.extend(self.everything());
                continue;
            }
            let Some(folder) = self.folders.get(&event.folder) else {
                continue;
            };
            let name = names::text(&event.name);
            let path = match &self.file {
                Some(file) if *file == name => self.root.clone(),
                Some(_) => continue,
                None if name.is_empty() || self.is_left_out_text(&name) => continue,
                None => names::within(folder, &name),
            };
            if event.is_written() {
                written.insert(path.clone());
            }
            touched.insert(path);
        }
        let mut changes = Vec::new();
        for path in touched {
            self.compare(inotify, &path, &written, &mut changes)?;
        }
        self.look_at_root(inotify, &mut changes)?;
        changes.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(changes)
    }

    fn compare(
        &mut self,
        inotify: &Inotify,
        path: &str,
        written: &BTreeSet<String>,
        changes: &mut Vec<Change>,
    ) -> io::Result<()> {
        let (old, new) = (self.states.get(path).copied(), state_at(path));
        match (old, new) {
            (None, None) => {}
            (None, Some(_)) => self.add(inotify, path.to_owned(), changes)?,
            (Some(_), None) => self.forget(inotify, path, changes),
            (Some(old), Some(new)) if old.is_same_folder(new) => {}
            (Some(old), Some(new)) => {
                if old.kind == Kind::Folder || new.kind == Kind::Folder {
                    self.forget(inotify, path, changes);
                    self.add(inotify, path.to_owned(), changes)?;
                } else if written.contains(path) || old != new {
                    self.states.insert(path.to_owned(), new);
                    changes.push(Change {
                        path: path.to_owned(),
                        what: Difference::Changed,
                    });
                }
            }
        }
        Ok(())
    }

    /// Everything that is there now, for when the system lost events.
    fn everything(&self) -> Vec<String> {
        if self.file.is_some() {
            return vec![self.root.clone()];
        }
        let mut found = Vec::new();
        let mut left = vec![self.root.clone()];
        while let Some(folder) = left.pop() {
            for path in self.inside(&folder).unwrap_or_default() {
                if state_at(&path).is_some_and(|state| state.kind == Kind::Folder) {
                    left.push(path.clone());
                }
                found.push(path);
            }
        }
        found
    }

    /// If the folder of the file that is watched is gone, nothing is left to watch. If another folder is in its
    /// place, that one is watched, and this says so.
    fn look_at_folder(&mut self, inotify: &Inotify) -> io::Result<bool> {
        let Some((old, folder)) = self.folders.pop_first() else {
            return Ok(false);
        };
        let path = path_of(&folder);
        let now = fs::metadata(&path).ok().map(|found| found.ino());
        self.is_over = now.is_none();
        let is_other = now.is_some_and(|number| number != self.number);
        let watched = if is_other {
            inotify.remove(old);
            inotify.add(&path, Links::Followed)?
        } else {
            old
        };
        self.folders.insert(watched, folder);
        self.number = now.unwrap_or(self.number);
        Ok(is_other)
    }

    /// If the folder that is watched is gone, so is everything in it, and nothing is left to watch.
    /// If another folder is in its place, that one is watched.
    fn look_at_root(&mut self, inotify: &Inotify, changes: &mut Vec<Change>) -> io::Result<()> {
        if self.file.is_some() {
            return Ok(());
        }
        let path = path_of(&self.root);
        let now = fs::metadata(&path).ok().map(|found| found.ino());
        if now == Some(self.number) {
            return Ok(());
        }
        let root = self.root.clone();
        let inside: Vec<String> = self.states.keys().cloned().collect();
        for path in inside {
            self.forget(inotify, &path, changes);
        }
        let Some(number) = now else {
            let what = Difference::Removed;
            changes.push(Change { path: root, what });
            self.is_over = true;
            return Ok(());
        };
        self.number = number;
        self.folders.clear();
        self.folders
            .insert(inotify.add(&path, Links::Followed)?, root.clone());
        for path in self.inside(&root)? {
            self.add(inotify, path, changes)?;
        }
        Ok(())
    }
}
