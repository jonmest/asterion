//! The copies of the standard library in the folder for files that can be made again, one for each
//! version of `asterion` (PKG-24). A new one replaces the old ones that nobody uses.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use rustix::fs::FlockOperation;
use sha2::{Digest, Sha256};

use crate::disk;
use crate::packages::lock;
use crate::packages::version::Version;

/// How many characters of the hash of the standard library are in the name of its folder.
const HASH_LENGTH: usize = 12;

/// The folder with the sources, in that of a version.
const SOURCES: &str = "stdlib";

/// The file whose time says when the copy was used last, and which a program locks while it uses
/// the copy.
const USED: &str = "used";

/// How long nobody has used a copy that is removed.
const UNUSED: Duration = Duration::from_secs(24 * 60 * 60);

/// How often a program that goes on says that it still uses a copy.
const AGAIN: Duration = Duration::from_secs(60 * 60);

/// How often a lock is tried that another program has, which only removes a few files.
const TRIES: u32 = 50;
const PAUSE: Duration = Duration::from_millis(20);

/// The copies that this program uses, by the folder of their version.
#[derive(Default)]
pub(crate) struct Copies {
    used: BTreeMap<PathBuf, OwnedFd>,
}

impl Copies {
    /// Writes the sources of this program where they are not there yet, and removes old copies if
    /// there was none of this version. `None` if there is no place for them.
    pub(crate) fn write(&mut self) -> Option<PathBuf> {
        let cache = disk::cache()?;
        let version = cache.join(library_version());
        let folder = version.join(SOURCES);
        let is_new = !disk::is_folder(&folder);
        disk::create_folder(&version).ok()?;
        // Without the lock, the worst is that the copy has to be written again.
        self.hold(&version).ok();
        for (module, text) in asterion_compile::library() {
            let path = asterion_lsp::library_file(&folder, module);
            if disk::read(&path).ok().as_deref() != Some(text.as_bytes()) {
                disk::write_read_only(&path, text.as_bytes()).ok()?;
            }
        }
        if is_new {
            // What cannot be removed now is there for the next version.
            remove_unused(&cache).ok();
        }
        Some(folder)
    }

    /// Says that a file of the library in `folder` is open, if that is such a copy.
    pub(crate) fn open(&mut self, folder: &Path) {
        if let Some(version) = version_of(folder) {
            // The copy can be one that this user cannot change, which nothing removes either.
            self.hold(version).ok();
        }
    }

    /// Locks the copy in the folder `version` until this program ends, and notes the time.
    fn hold(&mut self, version: &Path) -> io::Result<()> {
        let path = version.join(USED);
        if self.used.contains_key(version) {
            let is_long_ago = disk::stamp(&path).is_ok_and(|stamp| stamp.is_older_than(AGAIN));
            return if is_long_ago { note(&path) } else { Ok(()) };
        }
        for _ in 0..TRIES {
            let lock = disk::lock(&path, FlockOperation::NonBlockingLockShared)?;
            // Whoever had the lock may have removed the file.
            if let Some(lock) = lock.filter(|_| disk::is_file(&path)) {
                note(&path)?;
                self.used.insert(version.to_owned(), lock);
                return Ok(());
            }
            thread::sleep(PAUSE);
        }
        Ok(())
    }
}

/// Writes the file whose time says that a copy is used now.
fn note(path: &Path) -> io::Result<()> {
    disk::write(path, b"asterion uses the files beside this one\n")
}

/// The folder of the version whose copy is in `folder`, if that is a copy.
pub(crate) fn version_of(folder: &Path) -> Option<&Path> {
    let version = folder.parent()?;
    let is_copy = folder.file_name() == Some(OsStr::new(SOURCES));
    (is_copy && has_name_of_version(version)).then_some(version)
}

/// Whether a folder is called as [`library_version`] says, for any version.
fn has_name_of_version(folder: &Path) -> bool {
    let name = folder.file_name().and_then(OsStr::to_str);
    let parts = name.and_then(|name| name.rsplit_once('-'));
    parts.is_some_and(|(version, hash)| {
        let is_hexadecimal = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        Version::parse(version).is_some()
            && hash.len() == HASH_LENGTH
            && hash.bytes().all(is_hexadecimal)
    })
}

/// The name of the folder of the standard library of this program.
fn library_version() -> String {
    let mut hash = Sha256::new();
    for (module, text) in asterion_compile::library() {
        hash.update(module.as_bytes());
        hash.update([0]);
        hash.update(text.as_bytes());
        hash.update([0]);
    }
    let hex = lock::hex(&hash.finalize());
    let short = hex.get(..HASH_LENGTH).unwrap_or(&hex);
    format!("{}-{short}", env!("CARGO_PKG_VERSION"))
}

/// Removes the copies in `cache` that nobody used for a day. Everything else there stays, and links
/// are not followed.
fn remove_unused(cache: &Path) -> io::Result<()> {
    for entry in disk::entries(cache)? {
        let version = entry.path();
        if entry.file_type()?.is_dir() && has_name_of_version(&version) {
            // The others are looked at also if this one cannot be removed.
            remove_if_unused(&version).ok();
        }
    }
    Ok(())
}

fn remove_if_unused(version: &Path) -> io::Result<()> {
    let (sources, used) = (version.join(SOURCES), version.join(USED));
    for entry in disk::entries(version)? {
        let (path, kind) = (entry.path(), entry.file_type()?);
        let is_known = path == sources && kind.is_dir() || path == used && kind.is_file();
        if !is_known {
            return Ok(());
        }
    }
    // A copy from before there was this file has only the time when it was made.
    let had_file = disk::is_file(&used);
    let last = if had_file { &used } else { &sources };
    if !disk::stamp(last)?.is_older_than(UNUSED) {
        return Ok(());
    }
    let Some(_lock) = disk::lock(&used, FlockOperation::NonBlockingLockExclusive)? else {
        return Ok(());
    };
    // Another program may have used it a moment ago.
    if had_file && !disk::stamp(&used)?.is_older_than(UNUSED) {
        return Ok(());
    }
    disk::remove_folder(&sources)?;
    disk::remove(&used)?;
    disk::remove_empty_folder(version)
}
