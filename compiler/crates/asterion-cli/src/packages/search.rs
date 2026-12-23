//! Finds the packages of a program, and chooses the version of each one that is asked for by
//! version.

mod choices;
mod find;
pub(crate) mod nearest;
mod problem;

pub(crate) use choices::{Choices, Keep, Newer, Raised};
pub(crate) use find::{Found, all, find, find_fetched, find_with, git_folder, manifest};
pub(crate) use problem::{PackageError, other_asterion};
pub(crate) mod targets;
