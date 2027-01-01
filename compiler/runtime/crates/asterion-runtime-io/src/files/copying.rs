//! Copies of files, and of folders with all that is in them. Everything is copied to a new file next
//! to its place first, so nobody sees half of one.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, FileTimes, Metadata};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{text, values};

use super::facts::Kind;
use super::paths::{self, Place};
use super::permissions::Access;
use super::problems::{self, Failed, FileProblem};
use super::replacing::{self, Moment};
use super::tree::{self, Folder, Identity, Named, text_array};
use super::{names, opened};
use crate::results;

/// How many folders inside each other are copied. Every one of them is open, and the stack of a
/// thread has room for so many.
const DEEPEST: usize = 400;

/// The variants of `Links`, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Links {
    Kept,
    Followed,
    LeftOut,
}

/// `files.copy` of a file.
#[must_use]
pub fn copy_file(from: u64, to: u64, keep_dates: u64) -> Pair {
    let (from, to) = (text::string(from), text::string(to));
    let dates = if keep_dates == 0 {
        Dates::New
    } else {
        Dates::Kept
    };
    let work = move || {
        let tried = format!("copy `{from}` to");
        let source = Place::of_owned("copy", from)?;
        let target = Place::of_owned(tried, to)?;
        copy_one(&source, &target, dates)
    };
    problems::change(work, |()| results::ok_number(0))
}

/// Which dates a copy has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dates {
    New,
    Kept,
}

fn copy_one(source: &Place, target: &Place, dates: Dates) -> Result<(), Failed> {
    let (mut file, old) = opened::to_read(source)?;
    let not_made = |error: io::Error| target.not_made(&error);
    let failed = |error: io::Error| target.failed(&error);
    let access = Access::Like(old.mode());
    let (mut copy, replacing) = replacing::open(&target.path, access).map_err(not_made)?;
    copy_parts(&mut file, &mut copy).map_err(failed)?;
    let Some(replacing) = replacing else {
        return Ok(());
    };
    if dates == Dates::Kept {
        set_times(&copy, &old).map_err(failed)?;
    }
    replacing.keep(&copy, Moment::Lasting).map_err(failed)
}

/// How much is copied before a look at whether anybody still wants it.
const PART: u64 = 64 << 20;

/// How much a copy through reads and writes has at hand at a time.
const BUFFER: usize = 8192;

/// What a run of `copy_file_range` did.
enum Copied {
    /// It copied this many bytes, and reached the end or the limit.
    Done(u64),
    /// It copied this many bytes and the system does not do this here, so reads and writes go on.
    Fallback(u64),
}

/// Copies what is left of a file.
pub(super) fn copy_parts(from: &mut File, to: &mut File) -> io::Result<()> {
    let mut use_range = true;
    loop {
        let copied = if use_range {
            match copy_range(from, to, PART)? {
                Copied::Done(copied) => copied,
                Copied::Fallback(copied) => {
                    use_range = false;
                    copied + copy_buffer(from, to, PART - copied)?
                }
            }
        } else {
            copy_buffer(from, to, PART)?
        };
        if copied < PART {
            return Ok(());
        }
        problems::go_on()?;
    }
}

/// Copies up to `limit` bytes with the call that does it inside the system, and falls back to reads
/// and writes where the system, the file system, or the kind of file does not have it.
fn copy_range(from: &File, to: &File, limit: u64) -> io::Result<Copied> {
    let mut copied = 0u64;
    while copied < limit {
        let want = usize::try_from(limit - copied).unwrap_or(usize::MAX);
        // SAFETY: both files are open, and null offsets use and move the places of the files.
        let result = unsafe {
            libc::copy_file_range(
                from.as_raw_fd(),
                ptr::null_mut(),
                to.as_raw_fd(),
                ptr::null_mut(),
                want,
                0,
            )
        };
        if result > 0 {
            copied = copied.saturating_add(u64::try_from(result).unwrap_or(0));
            continue;
        }
        if result == 0 {
            return Ok(if copied == 0 {
                Copied::Fallback(0)
            } else {
                Copied::Done(copied)
            });
        }
        let error = io::Error::last_os_error();
        if error.kind() == io::ErrorKind::Interrupted {
            continue;
        }
        let fallback = matches!(
            error.raw_os_error(),
            Some(
                libc::ENOSYS
                    | libc::EXDEV
                    | libc::EINVAL
                    | libc::EPERM
                    | libc::EOPNOTSUPP
                    | libc::EBADF
                    | libc::EOVERFLOW
            )
        );
        return if fallback {
            Ok(Copied::Fallback(copied))
        } else {
            Err(error)
        };
    }
    Ok(Copied::Done(copied))
}

/// Copies up to `limit` bytes through a buffer on the stack.
fn copy_buffer(from: &mut File, to: &mut File, limit: u64) -> io::Result<u64> {
    let mut buffer = [0u8; BUFFER];
    let mut copied = 0u64;
    while copied < limit {
        let want = usize::try_from(limit - copied)
            .unwrap_or(usize::MAX)
            .min(BUFFER);
        let Some(room) = buffer.get_mut(..want) else {
            break;
        };
        let read = match from.read(room) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        to.write_all(buffer.get(..read).unwrap_or_default())?;
        copied = copied.saturating_add(u64::try_from(read).unwrap_or(0));
    }
    Ok(copied)
}

fn set_times(copy: &File, old: &Metadata) -> io::Result<()> {
    let times = FileTimes::new()
        .set_accessed(old.accessed()?)
        .set_modified(old.modified()?);
    copy.set_times(times)
}

/// `files.copy_folder`.
#[must_use]
pub fn copy_tree(from: u64, to: u64, links: u64, leave_out: u64) -> Pair {
    let (from, to) = (text::string(from), text::string(to));
    let leave_out = text_array(leave_out);
    let links = match values::tag(links) {
        0 => Links::Kept,
        1 => Links::Followed,
        _ => Links::LeftOut,
    };
    let work = move || {
        let tried = format!("copy `{from}` to");
        let source = Place::of_owned("copy", from)?;
        let target = Place::of_owned(tried, to)?;
        let mut copying = Copying {
            links,
            leave_out,
            from: source.text.clone(),
            above: Vec::new(),
        };
        copying.start(&source, &target)
    };
    problems::change(work, |()| results::ok_number(0))
}

/// A folder with all that is in it, while it is copied.
struct Copying {
    links: Links,
    leave_out: Vec<String>,
    /// The path of the whole folder, for messages.
    from: String,
    /// The folders that the present one is in, so that links in a circle are found.
    above: Vec<Identity>,
}

/// A folder and its copy, both open, and the paths that messages name.
struct Both {
    from: Folder,
    to: Folder,
    from_path: String,
    to_path: String,
}

/// Whether the folder of a copy was there before. Then it keeps its permissions and dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Made {
    Now,
    Before,
}

impl Copying {
    fn start(&mut self, source: &Place, target: &Place) -> Result<(), Failed> {
        let from = Folder::open(&source.path);
        let from = from.map_err(|error| paths::not_listed(source, &error))?;
        let made = if target.path.exists() {
            Made::Before
        } else {
            Made::Now
        };
        self.check_apart(source, target)?;
        fs::create_dir_all(&target.path).map_err(|error| target.not_made(&error))?;
        let to = Folder::open(&target.path).map_err(|error| target.failed(&error))?;
        let both = Both {
            from,
            to,
            from_path: source.text.clone(),
            to_path: target.text.clone(),
        };
        self.folder(&both, made)
    }

    /// Fails if the copy would be in the folder that is copied, which would never end.
    fn check_apart(&self, source: &Place, target: &Place) -> Result<(), Failed> {
        let from = fs::canonicalize(&source.path).map_err(|error| source.failed(&error))?;
        // The nearest folder of the copy that is there already.
        let mut near = target.path.clone();
        let real = loop {
            match fs::canonicalize(&near) {
                Ok(real) => break real,
                Err(_) if near.pop() && near != PathBuf::new() => {}
                Err(_) => break fs::canonicalize(".").unwrap_or_default(),
            }
        };
        if real.starts_with(&from) {
            let message = format!("it would be inside of `{}`", self.from);
            return Err(target.problem(FileProblem::Other(message)));
        }
        Ok(())
    }

    fn writing(&self, path: &str, error: &io::Error) -> Failed {
        Failed::of(format!("copy `{}` to", self.from), path, error)
    }

    /// Copies what is in a folder, and then what the folder itself has.
    fn folder(&mut self, both: &Both, made: Made) -> Result<(), Failed> {
        let reading = |error: io::Error| Failed::of("copy", &both.from_path, &error);
        let identity = both.from.identity();
        let identity = identity.map_err(reading)?;
        if self.above.contains(&identity) {
            return Err(reading(io::Error::from_raw_os_error(libc::ELOOP)));
        }
        if self.above.len() == DEEPEST {
            let message = format!("more than {DEEPEST} folders are inside each other");
            let problem = FileProblem::Other(message);
            return Err(Failed::new("copy", &both.from_path, problem));
        }
        self.above.push(identity);
        let mut names = both.from.names().map_err(reading)?;
        names.sort_by(|left, right| left.name.cmp(&right.name));
        for named in names {
            problems::go_on().map_err(reading)?;
            let is_left_out = !self.leave_out.is_empty()
                && names::fits_one(&names::text(&named.name), &self.leave_out);
            if !is_left_out {
                self.one(both, &named)?;
            }
        }
        self.above.pop();
        if made == Made::Now {
            let old = both.from.itself().metadata();
            let old = old.map_err(reading)?;
            replacing::take_over(both.to.itself(), &old)
                .and_then(|()| set_times(both.to.itself(), &old))
                .map_err(|error| self.writing(&both.to_path, &error))?;
        }
        Ok(())
    }

    /// Copies one thing in a folder. Pipes, sockets, and devices have no content that could be
    /// copied.
    fn one(&mut self, both: &Both, named: &Named) -> Result<(), Failed> {
        let name = &named.name;
        match named.kind {
            Kind::PlainFile => {
                let file = both.from.file(name);
                self.file(both, name, file)
            }
            Kind::Folder => {
                let folder = both.from.folder(name);
                self.inner(both, name, folder)
            }
            Kind::Link => match self.links {
                Links::Kept => self.link(both, name),
                Links::Followed => self.followed(both, name),
                Links::LeftOut => Ok(()),
            },
            Kind::Pipe | Kind::Socket | Kind::Device => Ok(()),
        }
    }

    /// Copies what a link leads to. The program asked for it, wherever that is.
    fn followed(&mut self, both: &Both, name: &OsStr) -> Result<(), Failed> {
        let path = names::within(&both.from_path, &names::text(name));
        let place = Place::of("copy", &path)?;
        let found = fs::metadata(&place.path).map_err(|error| place.failed(&error))?;
        if found.is_dir() {
            self.inner(both, name, Folder::open(&place.path))
        } else if found.is_file() {
            self.file(both, name, File::open(&place.path))
        } else {
            Ok(())
        }
    }

    /// Copies a folder in a folder.
    fn inner(
        &mut self,
        both: &Both,
        name: &OsStr,
        folder: io::Result<Folder>,
    ) -> Result<(), Failed> {
        let text = names::text(name);
        let from_path = names::within(&both.from_path, &text);
        let to_path = names::within(&both.to_path, &text);
        let from = folder.map_err(|error| Failed::of("copy", &from_path, &error))?;
        let made = match both.to.create(name) {
            Ok(()) => Made::Now,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Made::Before,
            Err(error) => return Err(self.writing(&to_path, &error)),
        };
        // A link in the place of the folder could lead anywhere, so it is not followed.
        let to = both.to.folder(name).map_err(|error| {
            let mut failed = self.writing(&to_path, &error);
            if tree::is_gone(&error) {
                failed.problem = FileProblem::NotFolder;
            }
            failed
        })?;
        let both = Both {
            from,
            to,
            from_path,
            to_path,
        };
        self.folder(&both, made)
    }

    fn file(&self, both: &Both, name: &OsStr, file: io::Result<File>) -> Result<(), Failed> {
        let text = names::text(name);
        let from_path = names::within(&both.from_path, &text);
        let mut file = file.map_err(|error| Failed::of("copy", &from_path, &error))?;
        let old = file
            .metadata()
            .map_err(|error| Failed::of("copy", &from_path, &error))?;
        if !old.is_file() {
            return Ok(());
        }
        self.placed(both, name, |new| {
            let mut copy = both.to.new_file(new)?;
            copy_parts(&mut file, &mut copy)?;
            replacing::take_over(&copy, &old)?;
            set_times(&copy, &old)
        })
    }

    fn link(&self, both: &Both, name: &OsStr) -> Result<(), Failed> {
        let target = both.from.link(name).map_err(|error| {
            let path = names::within(&both.from_path, &names::text(name));
            Failed::of("copy", &path, &error)
        })?;
        self.placed(both, name, |new| both.to.create_link(new, &target))
    }

    /// Makes something under a name that nothing has, and then gives it its own name in one step.
    fn placed(
        &self,
        both: &Both,
        name: &OsStr,
        make: impl FnOnce(&OsStr) -> io::Result<()>,
    ) -> Result<(), Failed> {
        let new = replacing::beside(Path::new("new"));
        let new = OsString::from(new);
        let renamed = make(&new).and_then(|()| both.to.rename(&new, name));
        renamed.map_err(|error| {
            both.to.remove(&new).ok();
            let path = names::within(&both.to_path, &names::text(name));
            self.writing(&path, &error)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::io::Write;
    use std::os::fd::OwnedFd;
    use std::path::PathBuf;
    use std::{env, process};

    use super::copy_parts;

    fn folder(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("asterion-copy-{name}-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    // [PRG-13]
    #[test]
    fn a_file_is_copied_whole_and_a_pipe_through_the_buffer() {
        let folder = folder("parts");
        let from_path = folder.join("from");
        let to_path = folder.join("to");
        fs::write(&from_path, b"abcdef").unwrap();
        let mut from = File::open(&from_path).unwrap();
        let mut to = File::create(&to_path).unwrap();
        copy_parts(&mut from, &mut to).unwrap();
        assert_eq!(fs::read(&to_path).unwrap(), b"abcdef");

        let (reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(b"through a pipe").unwrap();
        drop(writer);
        let mut from = File::from(OwnedFd::from(reader));
        let mut to = File::create(&to_path).unwrap();
        copy_parts(&mut from, &mut to).unwrap();
        assert_eq!(fs::read(&to_path).unwrap(), b"through a pipe");
        fs::remove_dir_all(folder).unwrap();
    }
}
