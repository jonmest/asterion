//! The files of foreign code that a program uses.

use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::disk;
use crate::program::Place;

/// A function of foreign code that a program uses.
#[derive(Clone, Copy)]
pub(crate) struct Wanted<'program> {
    pub(crate) name: &'program str,
    /// The file that it should be in, from the folder of its package.
    pub(crate) file: &'program str,
    /// The place of its package in the list of packages.
    pub(crate) package: usize,
}

impl Wanted<'_> {
    /// The file of the function.
    fn path(&self, places: &[Place]) -> PathBuf {
        let folder = self.place(places).map(|place| &*place.foreign);
        folder.unwrap_or(Path::new(".")).join(self.file)
    }

    /// Where its package is.
    fn place<'places>(&self, places: &'places [Place]) -> Option<&'places Place> {
        places.get(self.package).or(places.first())
    }

    /// The content of the file.
    pub(crate) fn read(&self, places: &[Place]) -> io::Result<Vec<u8>> {
        let folder = self.place(places).map(|place| &*place.folder);
        disk::read_inside(folder.unwrap_or(Path::new(".")), &self.path(places))
    }
}

/// Whether the files of foreign code are there. Reports the first one that is not.
pub(crate) fn has_foreign_files<'program>(
    functions: impl Iterator<Item = Wanted<'program>>,
    places: &[Place],
    err: &mut impl Write,
) -> io::Result<bool> {
    for function in functions {
        let file = function.path(places);
        if let Err(error) = function.read(places) {
            let (file, name) = (file.display(), function.name);
            writeln!(
                err,
                "{file}: {error}. The function `{name}` should be in it"
            )?;
            return Ok(false);
        }
    }
    Ok(true)
}

/// A number that changes with the JavaScript of the packages.
pub(crate) fn hash(places: &[Place]) -> u64 {
    let mut hasher = DefaultHasher::new();
    let files = places.iter().map(|place| disk::all_files(&place.foreign));
    let is_code = |file: &PathBuf| {
        let end = file.extension().unwrap_or_default();
        end == "js" || end == "mjs"
    };
    for file in files.flat_map(Result::unwrap_or_default).filter(is_code) {
        disk::read(&file).unwrap_or_default().hash(&mut hasher);
        file.hash(&mut hasher);
    }
    hasher.finish()
}

/// The addresses of the folders with the files of foreign code, one for each package, so that Node
/// finds them.
pub(crate) fn addresses(places: &[Place]) -> io::Result<Vec<String>> {
    places.iter().map(|place| address(&place.foreign)).collect()
}

fn address(folder: &Path) -> io::Result<String> {
    let folder = disk::full_path(folder)?;
    let mut address = "file://".to_owned();
    for byte in folder.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(byte) {
            address.push(char::from(*byte));
        } else {
            write!(address, "%{byte:02X}").ok();
        }
    }
    address.push('/');
    Ok(address)
}
