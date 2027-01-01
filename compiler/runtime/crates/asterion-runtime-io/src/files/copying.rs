//! Copies of files, and of folders with all that is in them. Everything is copied to a new file next
//! to its place first, so nobody sees half of one.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, FileTimes, Metadata};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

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

/// Copies what is left of a file.
pub(super) fn copy_parts(from: &mut File, to: &mut File) -> io::Result<()> {
    while io::copy(&mut from.take(PART), to)? == PART {
        problems::go_on()?;
    }
    Ok(())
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
