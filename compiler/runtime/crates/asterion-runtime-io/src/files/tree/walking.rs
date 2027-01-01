//! `files.walk`: everything below a folder, one after the other.

use std::ffi::OsString;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{arrays, text, values};

use super::folder::{self, Folder};
use crate::files::facts::Kind;
use crate::files::names;
use crate::files::paths::{self, Entry, Place};
use crate::files::problems::Failed;
use crate::handles::{self, Handle, HasHandle, Opened};
use crate::reactor::{self, Work};
use crate::results;

/// A walk through a folder. Only the folders on the way to where it is are open.
struct Walk {
    /// What was found and not given yet, the next one last.
    waiting: Vec<Found>,
    /// The folder that was given last, whose content comes next.
    entering: Option<Found>,
    leave_out: Vec<String>,
    /// How many folders below the first one are gone through at most.
    deepest: u64,
}

/// Something that a walk found.
struct Found {
    path: String,
    name: OsString,
    kind: Kind,
    /// The folder that it is in.
    folder: Arc<Folder>,
    /// 1 for what is directly in the first folder.
    depth: u64,
}

/// What a walk can say without the system.
enum Ready {
    Found(Entry),
    End,
    /// A folder has to be read first.
    NotYet,
}

/// A walk that a program goes on with.
impl HasHandle for Mutex<Walk> {
    const HANDLE: Handle = Handle::Walk;
    const FIELD: u32 = 1;
}

impl Walk {
    fn open(place: &Place, leave_out: Vec<String>, deepest: u64) -> Result<Walk, Failed> {
        let opened = Folder::open(&place.path);
        let folder = opened.map_err(|error| paths::not_listed(place, &error))?;
        let mut walk = Walk {
            waiting: Vec::new(),
            entering: None,
            leave_out,
            deepest,
        };
        if deepest > 0 {
            walk.enter(&place.text, folder, 1)
                .map_err(|error| place.failed(&error))?;
        }
        Ok(walk)
    }

    /// Finds what is in a folder, all of it `depth` below the start.
    fn enter(&mut self, path: &str, folder: Folder, depth: u64) -> io::Result<()> {
        let folder = Arc::new(folder);
        let mut found: Vec<Found> = Vec::new();
        for named in folder.names()? {
            if !self.leave_out.is_empty()
                && names::fits_one(&names::text(&named.name), &self.leave_out)
            {
                continue;
            }
            found.push(Found {
                path: names::within_os(path, &named.name),
                name: named.name,
                kind: named.kind,
                folder: Arc::clone(&folder),
                depth,
            });
        }
        found.sort_by(|left, right| right.path.cmp(&left.path));
        self.waiting.extend(found);
        Ok(())
    }

    /// The next one, if nothing has to be read before.
    fn ready(&mut self) -> Ready {
        if self.entering.is_some() {
            return Ready::NotYet;
        }
        let Some(found) = self.waiting.pop() else {
            return Ready::End;
        };
        if found.kind == Kind::Folder && found.depth < self.deepest {
            let entry = Entry {
                path: found.path.clone(),
                kind: found.kind,
            };
            self.entering = Some(found);
            Ready::Found(entry)
        } else {
            Ready::Found(Entry {
                path: found.path,
                kind: found.kind,
            })
        }
    }

    /// The next one, or why the content of the last folder cannot be known. The walk goes on then.
    fn next(&mut self) -> Result<Option<Entry>, Failed> {
        if let Some(found) = self.entering.take() {
            let opened = found.folder.folder(&found.name);
            let depth = found.depth + 1;
            let entered = opened.and_then(|folder| self.enter(&found.path, folder, depth));
            match entered {
                Err(error) if !folder::is_gone(&error) => {
                    return Err(Failed::of("list", &found.path, &error));
                }
                // One that was removed meanwhile has nothing in it any more.
                Ok(()) | Err(_) => {}
            }
        }
        match self.ready() {
            Ready::Found(entry) => Ok(Some(entry)),
            Ready::End | Ready::NotYet => Ok(None),
        }
    }
}

/// The operation behind `files.walk` and `Files.try_walk`.
#[must_use]
pub fn walk(path: u64, leave_out: u64, depth: u64) -> Pair {
    let leave_out = text_array(leave_out);
    let deepest = if values::tag(depth) == 0 {
        objects::field(depth, 0)
    } else {
        u64::MAX
    };
    let work = move |place: &Place| Walk::open(place, leave_out, deepest);
    paths::with_path("list", path, work, |walk| {
        let Opened { number, held } = handles::opened(Arc::new(Mutex::new(walk)));
        results::ok_object(values::fields(0, &[number, held], 0b10))
    })
}

/// The texts of an array of the program.
pub(crate) fn text_array(array: u64) -> Vec<String> {
    let elements = 0..arrays::length(array);
    elements
        .map(|position| text::string(arrays::element(array, position)))
        .collect()
}

/// The next entry of a walk: `None` at the end, and otherwise a `Result`.
#[must_use]
pub fn next_entry(walk: u64) -> Pair {
    let Some(walk) = handles::find::<Mutex<Walk>>(walk) else {
        return Pair {
            value: text::none(),
            status: 0,
        };
    };
    let ready = walk
        .try_lock()
        .map_or(Ready::NotYet, |mut walk| walk.ready());
    let known = match ready {
        Ready::Found(entry) => Some(Some(entry)),
        Ready::End => Some(None),
        Ready::NotYet => None,
    };
    if let Some(entry) = known {
        return Pair {
            value: found_object(Ok(entry)),
            status: 0,
        };
    }
    let work = move || walk.lock().unwrap_or_else(PoisonError::into_inner).next();
    results::answer(reactor::wait_blocking(Work::File, work), found_object)
}

/// The value of `Option[Result[Entry, FileError]]`.
fn found_object(found: Result<Option<Entry>, Failed>) -> u64 {
    match found {
        Ok(None) => text::none(),
        Ok(Some(entry)) => text::some_object(results::ok_object(entry.object())),
        Err(failed) => text::some_object(results::err(failed.object())),
    }
}

/// Ends the walk of a `Held`, when the last reference to that went.
pub fn unused(held: u64) {
    drop(handles::take_back::<Mutex<Walk>>(held));
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::{env, fs, process};

    use super::Walk;
    use crate::files::paths::Place;

    // [PRG-53]
    #[test]
    fn a_link_in_the_place_of_a_folder_leads_a_walk_nowhere() {
        let root = env::temp_dir().join(format!("asterion-walk-{}", process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(root.join("tree/sub")).unwrap();
        fs::create_dir_all(root.join("secret")).unwrap();
        fs::write(root.join("secret/key"), "").unwrap();
        let place = Place::of("list", root.join("tree").to_str().unwrap()).unwrap();
        let mut walk = Walk::open(&place, Vec::new(), u64::MAX).unwrap();
        let first = walk.next().unwrap().unwrap();
        assert!(first.path.ends_with("tree/sub"));
        fs::remove_dir(root.join("tree/sub")).unwrap();
        symlink(root.join("secret"), root.join("tree/sub")).unwrap();
        assert!(walk.next().unwrap().is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
