//! The files that a program consists of, as the caller gives them.

use asterion_resolve::{Layer, Offer, PackageTargets};

use crate::files::Excerpt;

/// Whether a source file is in the `tests/` folder next to `src/` (MOD-03).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Origin {
    /// In `src/`, or in another folder of the package.
    #[default]
    Source,
    /// In the `tests/` folder next to `src/`.
    Tests,
    /// In a comment of a file (CMD-05). It is a test file that nothing can import.
    Example,
}

/// A source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// The path that messages show.
    pub path: String,
    /// The path that imports use, such as `domain/order` (MOD-01).
    pub module: String,
    /// The content.
    pub text: String,
    /// Where the file is in its package.
    pub origin: Origin,
}

/// A package: a program, or code that programs and other packages use (PKG-01).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Package {
    /// The name that other packages import it with.
    pub name: Option<String>,
    /// The versions that its version is compatible with, such as `1.x`, if it has a version.
    /// Two packages with different texts here cannot stand in for each other (PKG-14).
    pub line: Option<String>,
    /// The packages that it may import.
    pub dependencies: Vec<Dependency>,
    /// The layers that its modules belong to (PKG-09).
    pub layers: Vec<Layer>,
    /// What it is compiled for (PKG-03).
    pub targets: PackageTargets,
    /// Whether it comes from elsewhere, so that nobody here can change it.
    pub is_fetched: bool,
    /// The other packages of the program that it does not depend on, and how it would list them.
    pub offers: Vec<Offer>,
    /// Its files.
    pub sources: Vec<Source>,
    /// Its code that is not a whole file.
    pub excerpts: Vec<Excerpt>,
}

/// A package that another one may import (PKG-05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// The name that imports start with.
    pub name: String,
    /// Its place in the list of all packages.
    pub package: usize,
    /// Which modules may import it.
    pub used: Used,
}

/// Which modules of a package may import a dependency.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Used {
    /// All of them.
    #[default]
    Everywhere,
    /// Only in test files (PKG-18).
    InTests,
}
