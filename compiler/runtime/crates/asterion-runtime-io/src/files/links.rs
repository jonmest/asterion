//! Links: making them, and where they lead.

use std::fs;
use std::os::unix::fs::symlink;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::text;

use super::names;
use super::paths::{self, Place};
use super::problems;
use crate::results;

/// `Files.create_link(path, to)`.
#[must_use]
pub fn create_link(path: u64, to: u64) -> Pair {
    let (path, to) = (text::string(path), text::string(to));
    let work = move || {
        let place = Place::of_owned("create the link", path)?;
        let target = Place::of_owned("create a link to", to)?;
        // The system says the same as for a missing folder of the link.
        if target.text.is_empty() {
            return Err(target.problem(problems::FileProblem::NotFound));
        }
        symlink(&target.path, &place.path).map_err(|error| place.not_made(&error))
    };
    problems::change(work, |()| results::ok_number(0))
}

/// `Files.create_hard_link(path, to)`.
#[must_use]
pub fn create_hard_link(path: u64, to: u64) -> Pair {
    let (path, to) = (text::string(path), text::string(to));
    let work = move || {
        let place = Place::of_owned("create the link", path)?;
        let target = Place::of_owned("create a link to", to)?;
        // The system does not say which of the two is missing.
        let found = fs::symlink_metadata(&target.path);
        let found = found.map_err(|error| target.failed(&error))?;
        if found.is_dir() {
            return Err(target.problem(problems::FileProblem::IsFolder));
        }
        fs::hard_link(&target.path, &place.path).map_err(|error| place.not_made(&error))
    };
    problems::change(work, |()| results::ok_number(0))
}

/// `Files.read_link(path)`.
#[must_use]
pub fn read_link(path: u64) -> Pair {
    let work = |place: &Place| {
        let found = fs::symlink_metadata(&place.path).map_err(|error| place.failed(&error))?;
        if !found.is_symlink() {
            let message = "it is not a link".to_owned();
            return Err(place.problem(problems::FileProblem::Other(message)));
        }
        let target = fs::read_link(&place.path).map_err(|error| place.failed(&error))?;
        Ok(names::text(target.as_os_str()))
    };
    paths::with_path("read the link", path, work, |to| {
        results::ok_object(text::new(&to))
    })
}

/// `Files.real_path(path)`.
#[must_use]
pub fn real_path(path: u64) -> Pair {
    let work = |place: &Place| {
        let real = fs::canonicalize(&place.path).map_err(|error| place.failed(&error))?;
        Ok(names::text(real.as_os_str()))
    };
    paths::with_path("find", path, work, |real| {
        results::ok_object(text::new(&real))
    })
}
