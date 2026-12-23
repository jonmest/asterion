//! `asterion.toml`: what it says about a package, and messages about what is wrong in it (PKG-01).

mod mistake;
mod problem;
mod read;

pub(crate) use mistake::{At, Mistake};
pub(crate) use problem::ManifestError;
pub(crate) use read::{
    Commit, Dependency, FILE, Manifest, Source, Versioned, check_name, is_address, is_commit,
    is_inside_repository, only_keys, parse,
};
