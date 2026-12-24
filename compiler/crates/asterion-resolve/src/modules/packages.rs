//! Which modules a program has, and which package each one belongs to.

use std::collections::{BTreeMap, BTreeSet};

use asterion_span::{FileId, UnorderedMap};
use asterion_spec::library::paths;

use crate::modules::layers::Layer;
use crate::modules::passed_on::PassedOn;
use crate::modules::targets::PackageTargets;

/// The module that `import name` stands for, if `name` is a dependency (PKG-05).
const LIB: &str = "lib";

/// A package of a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackageId(u32);

impl PackageId {
    /// The package that is compiled. Its `main` starts the program, and its tests run.
    pub const PROGRAM: Self = Self(0);
    /// The standard library.
    pub const LIBRARY: Self = Self(1);

    /// The package at `index` in a list that starts with the program itself.
    #[must_use]
    pub fn at(index: usize) -> Self {
        match u32::try_from(index) {
            Ok(0) => Self::PROGRAM,
            Ok(index) => Self(index.saturating_add(1)),
            Err(_) => Self(u32::MAX),
        }
    }
}

/// The path of each module in its package.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Paths {
    files: BTreeMap<PackageId, BTreeMap<String, FileId>>,
    /// The path of each file, which another file can have by now.
    paths: UnorderedMap<FileId, String>,
}

impl Paths {
    /// Gives a file its path. Returns the file that had it before.
    fn insert(&mut self, package: PackageId, path: String, file: FileId) -> Option<FileId> {
        self.paths.insert(file, path.clone());
        self.files.entry(package).or_default().insert(path, file)
    }

    fn remove(&mut self, package: PackageId, path: &str) {
        if let Some(files) = self.files.get_mut(&package) {
            files.remove(path);
        }
    }

    fn find(&self, package: PackageId, path: &str) -> Option<FileId> {
        self.files.get(&package)?.get(path).copied()
    }

    /// The path of a file in this package.
    fn of(&self, package: PackageId, file: FileId) -> Option<&str> {
        let path = self.paths.get(&file)?;
        (self.find(package, path) == Some(file)).then_some(path)
    }

    /// All modules, sorted by package and path.
    fn iter(&self) -> impl Iterator<Item = (PackageId, &str, FileId)> {
        let packages = self.files.iter();
        packages.flat_map(|(package, files)| {
            let files = files.iter();
            files.map(|(path, file)| (*package, path.as_str(), *file))
        })
    }
}

/// The modules of a program, by package and path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Modules {
    files: Paths,
    owners: UnorderedMap<FileId, PackageId>,
    /// The modules of the standard library that the program does not reach. Nothing in it means one
    /// of them, but a message can name them.
    left_out: BTreeMap<String, FileId>,
    /// The file whose names every module knows (MOD-19). It has no path, so nothing imports it.
    prelude: Option<FileId>,
    pub(super) names: BTreeMap<PackageId, String>,
    /// The files in the `tests/` folder next to `src/` (MOD-03).
    tests: UnorderedMap<FileId, ()>,
    /// The files with an example in a comment (CMD-05), which nothing can import.
    examples: UnorderedMap<FileId, ()>,
    dependencies: BTreeMap<(PackageId, String), PackageId>,
    /// The line of `[dependencies]` that would add a package that is not one yet.
    offers: BTreeMap<(PackageId, String), String>,
    /// The dependencies that only test files may import (PKG-18).
    for_tests: BTreeSet<(PackageId, String)>,
    /// The layers of each package (PKG-09).
    pub(super) layers: BTreeMap<PackageId, Vec<Layer>>,
    /// The targets of each package (PKG-03).
    pub(super) targets: BTreeMap<PackageId, PackageTargets>,
    /// What the modules pass on (MOD-33).
    pub(super) passed_on: PassedOn,
}

/// The line of `[dependencies]` that would let a package import another package of the program.
/// It is only used to say so in the message about an import that is not allowed (PKG-06).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// The name that imports start with.
    pub name: String,
    /// The line, such as `ui = { path = "../ui" }`.
    pub entry: String,
}

/// Why a module that is not a test file cannot import something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnlyForTests {
    /// It is a test file (MOD-03).
    TestFile,
    /// It is in a dependency for tests (PKG-18).
    Dependency,
}

/// Whether the last part of a module path ends in `_test` (MOD-03).
fn has_test_name(path: &str) -> bool {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    name.ends_with("_test")
}

impl Modules {
    /// Adds the module `path`, such as `domain/order`, to the program itself. Returns the file it
    /// had before.
    pub fn insert(&mut self, path: impl Into<String>, file: FileId) -> Option<FileId> {
        self.insert_into(PackageId::PROGRAM, path, file)
    }

    /// Adds a module of the standard library that no import of the program leads to. It is only
    /// there for messages: [`Modules::find`] does not find it.
    pub fn leave_out(&mut self, path: impl Into<String>, file: FileId) {
        self.owners.insert(file, PackageId::LIBRARY);
        self.left_out.insert(path.into(), file);
    }

    /// Whether a file is a module of the standard library that the program does not reach.
    pub(crate) fn is_left_out(&self, file: FileId) -> bool {
        self.left_out.values().any(|other| *other == file)
    }

    /// The modules of the standard library that the program does not reach.
    pub(crate) fn left_out(&self) -> impl Iterator<Item = FileId> {
        self.left_out.values().copied()
    }

    /// The path of a module of the standard library that the program does not reach.
    pub(crate) fn path_of_left_out(&self, file: FileId) -> Option<&str> {
        let mut left_out = self.left_out.iter();
        let (path, _) = left_out.find(|(_, other)| **other == file)?;
        Some(path)
    }

    /// Adds the module `path` to a package. Returns the file it had before.
    pub fn insert_into(
        &mut self,
        package: PackageId,
        path: impl Into<String>,
        file: FileId,
    ) -> Option<FileId> {
        self.owners.insert(file, package);
        self.files.insert(package, path.into(), file)
    }

    /// Adds a module in the `tests/` folder next to `src/` to a package. Returns the file it had
    /// before.
    pub fn insert_test_into(
        &mut self,
        package: PackageId,
        path: impl Into<String>,
        file: FileId,
    ) -> Option<FileId> {
        self.tests.insert(file, ());
        self.insert_into(package, path, file)
    }

    /// Adds a file with an example to a package. It is a test file, which nothing can import, and
    /// it can also import the modules of its package as other packages do.
    pub fn insert_example_into(&mut self, package: PackageId, file: FileId) {
        self.tests.insert(file, ());
        self.examples.insert(file, ());
        self.owners.insert(file, package);
    }

    /// Gives a package its name.
    pub fn name(&mut self, package: PackageId, name: impl Into<String>) {
        self.names.insert(package, name.into());
    }

    /// Lets the modules of `package` import those of `on` under `name`.
    pub fn depend(&mut self, package: PackageId, name: impl Into<String>, on: PackageId) {
        self.dependencies.insert((package, name.into()), on);
    }

    /// Remembers the lines of `[dependencies]` that would let `package` import other packages.
    pub fn offer(&mut self, package: PackageId, offers: &[Offer]) {
        for Offer { name, entry } in offers {
            self.offers.insert((package, name.clone()), entry.clone());
        }
    }

    /// The line of `[dependencies]` that would let the package of `from` import `name`, if it is
    /// known (PKG-06).
    #[must_use]
    pub fn offer_for(&self, from: FileId, name: &str) -> Option<&str> {
        let offer = self.offers.get(&(self.package_of(from), name.to_owned()));
        offer.map(String::as_str)
    }

    /// Lets only the test files of `package` import the modules of `on` under `name`.
    pub fn depend_for_tests(&mut self, package: PackageId, name: impl Into<String>, on: PackageId) {
        let name = name.into();
        self.for_tests.insert((package, name.clone()));
        self.depend(package, name, on);
    }

    /// Whether a file is a test file (MOD-03).
    #[must_use]
    pub fn is_test_file(&self, file: FileId) -> bool {
        if self.tests.get(&file).is_some() {
            return true;
        }
        self.module_path(file).is_some_and(has_test_name)
    }

    /// Why the file `from` cannot use `import path`, although the module exists: only test files
    /// can import it.
    #[must_use]
    pub fn only_for_tests(&self, from: FileId, path: &str) -> Option<OnlyForTests> {
        if self.is_test_file(from) || self.find_in(PackageId::LIBRARY, path).is_some() {
            return None;
        }
        let package = self.package_of(from);
        let first = path.split_once('/').map_or(path, |(first, _)| first);
        if self.for_tests.contains(&(package, first.to_owned())) {
            return Some(OnlyForTests::Dependency);
        }
        let is_dependency = self.dependencies.contains_key(&(package, first.to_owned()));
        let target = self.find_from(from, path)?;
        (!is_dependency && self.is_test_file(target)).then_some(OnlyForTests::TestFile)
    }

    /// The file of a module of the standard library or of the program itself.
    #[must_use]
    pub fn find(&self, path: &str) -> Option<FileId> {
        // The standard library needs its own modules, so they come before others with the same
        // path.
        let library = self.find_in(PackageId::LIBRARY, path);
        library.or_else(|| self.find_in(PackageId::PROGRAM, path))
    }

    /// The file that `import path` means in the file `from` (PKG-05).
    #[must_use]
    pub fn find_from(&self, from: FileId, path: &str) -> Option<FileId> {
        if let Some(file) = self.find_in(PackageId::LIBRARY, path) {
            return Some(file);
        }
        let package = self.package_of(from);
        let (first, rest) = path.split_once('/').unwrap_or((path, LIB));
        match self.dependencies.get(&(package, first.to_owned())) {
            Some(dependency) => self.find_in(*dependency, rest),
            None => self.find_in(package, path).or_else(|| {
                let is_own = self.names.get(&package).is_some_and(|name| name == first);
                let is_example = self.examples.get(&from).is_some();
                self.find_in(package, rest).filter(|_| is_own && is_example)
            }),
        }
    }

    /// The file of a module of the standard library, also if the program does not reach it.
    pub(super) fn find_in_library(&self, path: &str) -> Option<FileId> {
        let left_out = || self.left_out.get(path).copied();
        self.find_in(PackageId::LIBRARY, path).or_else(left_out)
    }

    fn find_in(&self, package: PackageId, path: &str) -> Option<FileId> {
        self.files.find(package, path)
    }

    /// The package of a file. A file that was never added belongs to the program itself.
    #[must_use]
    pub fn package_of(&self, file: FileId) -> PackageId {
        let owner = self.owners.get(&file).copied();
        owner.unwrap_or(PackageId::PROGRAM)
    }

    /// Whether `name` is a package of the program that the package of `from` does not depend on
    /// (PKG-06).
    #[must_use]
    pub fn is_other_package(&self, from: FileId, name: &str) -> bool {
        let package = self.package_of(from);
        let mut others = self.names.iter().filter(|(other, _)| **other != package);
        let is_known = others.any(|(_, known)| known == name);
        is_known && !self.dependencies.contains_key(&(package, name.to_owned()))
    }

    /// Remembers that a file belongs to the standard library, and not to the package that is
    /// compiled.
    pub fn add_to_library(&mut self, file: FileId) {
        let before = self.owners.insert(file, PackageId::LIBRARY);
        let before = before.unwrap_or(PackageId::LIBRARY);
        let Some(path) = self.files.of(before, file).map(str::to_owned) else {
            self.prelude = Some(file);
            return;
        };
        if before != PackageId::LIBRARY {
            self.files.remove(before, &path);
            self.files.insert(PackageId::LIBRARY, path, file);
        }
    }

    /// The file whose names every module knows (MOD-19).
    pub(crate) fn prelude(&self) -> Option<FileId> {
        self.prelude
    }

    /// Whether a file belongs to the standard library.
    #[must_use]
    pub fn is_in_library(&self, file: FileId) -> bool {
        self.package_of(file) == PackageId::LIBRARY
    }

    /// The modules of a package without its test files, with the paths that they have there.
    pub(crate) fn files_of(&self, package: PackageId) -> impl Iterator<Item = (String, FileId)> {
        let files = self.files.iter();
        let files = files.filter(move |(of, _, file)| *of == package && !self.is_test_file(*file));
        files.map(|(_, path, file)| (path.to_owned(), file))
    }

    /// The modules of its own that a type of the standard library can have for its functions, the one
    /// that counts first, such as `std/core/option` for `Option`: in the folder of its module, in the
    /// folder that this module is, in `std/core`, or in `std` (MOD-41).
    pub fn of_library_type(&self, declared_in: FileId, name: &str) -> impl Iterator<Item = FileId> {
        let mut module = String::new();
        for (index, character) in name.char_indices() {
            if character.is_uppercase() && index > 0 {
                module.push('_');
            }
            module.extend(character.to_lowercase());
        }
        let mut folders = Vec::new();
        if self.is_in_library(declared_in) {
            // The prelude has no path.
            let own = self.module_path(declared_in);
            let around = own.and_then(|own| Some(own.rsplit_once('/')?.0));
            folders.extend([around, own, Some(paths::CORE), Some(paths::LIBRARY)]);
        }
        let folders = folders.into_iter().flatten().map(str::to_owned);
        folders.filter_map(move |folder| self.find(&format!("{folder}/{module}")))
    }

    /// All modules with the path that messages show, sorted by package and path.
    pub fn iter(&self) -> impl Iterator<Item = (String, FileId)> {
        let files = self.files.iter();
        files.map(|(package, path, file)| (self.shown(package, path), file))
    }

    /// The paths that the file `from` can import.
    pub fn importable_from(&self, from: FileId) -> impl Iterator<Item = String> {
        let reached = self.reached_from(from);
        reached.chain(self.left_out.keys().cloned())
    }

    /// The modules that the file `from` can import, with their paths, also those that the program
    /// does not reach yet: first those of its package, then those of the standard library.
    pub(crate) fn importable_files(&self, from: FileId) -> Vec<(String, FileId)> {
        let reached = self.reached_from(from);
        let files = reached.filter_map(|path| Some((path.clone(), self.find_from(from, &path)?)));
        let left_out = self.left_out.iter();
        let mut files: Vec<_> = files
            .chain(left_out.map(|(path, file)| (path.clone(), *file)))
            .collect();
        files.sort_by_cached_key(|(path, file)| (self.package_of(*file), path.clone()));
        files
    }

    /// The paths of the modules of the program that the file `from` can import.
    fn reached_from(&self, from: FileId) -> impl Iterator<Item = String> {
        let package = self.package_of(from);
        let is_test = self.is_test_file(from);
        let mut usable = BTreeSet::new();
        for ((user, name), on) in &self.dependencies {
            let for_tests = self.for_tests.contains(&(*user, name.clone()));
            if *user == package && (is_test || !for_tests) {
                usable.insert(*on);
            }
        }
        let files = self.files.iter();
        let files = files.filter(move |(other, _, file)| {
            let visible =
                *other == package || *other == PackageId::LIBRARY || usable.contains(other);
            visible && (is_test || !self.is_test_file(*file))
        });
        files.map(move |(other, path, _)| {
            if other == package {
                path.to_owned()
            } else {
                self.shown(other, path)
            }
        })
    }

    /// The names of the dependencies that the file `from` can import, sorted.
    #[must_use]
    pub fn dependency_names(&self, from: FileId) -> Vec<String> {
        let package = self.package_of(from);
        let is_test = self.is_test_file(from);
        let names = self.dependencies.keys();
        let names = names.filter(|(user, name)| {
            *user == package && (is_test || !self.for_tests.contains(&(*user, name.clone())))
        });
        names.map(|(_, name)| name.clone()).collect()
    }

    /// Whether `first` begins the path of a module that the file `from` can import, or names a
    /// dependency of its package.
    #[must_use]
    pub fn starts_an_import(&self, from: FileId, first: &str) -> bool {
        let names = self.dependency_names(from);
        let mut paths = self.importable_from(from);
        let begins = |path: &String| path.split('/').next() == Some(first);
        names.iter().any(|name| name == first) || paths.any(|path| begins(&path))
    }

    /// Whether the package depends on a package with this name (PKG-05).
    pub(super) fn has_dependency(&self, package: PackageId, name: &str) -> bool {
        self.dependencies.contains_key(&(package, name.to_owned()))
    }

    /// The path of the module in `file`, as imports write it.
    pub(super) fn module_path(&self, file: FileId) -> Option<&str> {
        self.files.of(self.package_of(file), file)
    }

    /// The path of the module in `file`, as messages show it.
    #[must_use]
    pub fn path_of(&self, file: FileId) -> Option<String> {
        let package = self.package_of(file);
        let path = self.files.of(package, file)?;
        Some(self.shown(package, path))
    }

    /// The path that the file `from` imports the module in `file` by.
    pub(super) fn path_from(&self, from: FileId, file: FileId) -> Option<String> {
        if self.package_of(from) == self.package_of(file) {
            return self.module_path(file).map(str::to_owned);
        }
        self.path_of(file)
    }

    /// A module of a dependency is shown as it is imported: `postgres/pool`, or `postgres`.
    fn shown(&self, package: PackageId, path: &str) -> String {
        match self.names.get(&package) {
            Some(name) if package != PackageId::PROGRAM && path == LIB => name.clone(),
            Some(name) if package != PackageId::PROGRAM => format!("{name}/{path}"),
            Some(_) | None => path.to_owned(),
        }
    }
}
