//! Links: making them, and where they lead.

use std::fs;
use std::os::unix::fs::symlink;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::text;

use super::names;
use super::paths::{self, Place};
use super::problems::{self, Failed, FileProblem};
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
            return Err(target.problem(FileProblem::NotFound));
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
        hard_link(&place, &target)
    };
    problems::change(work, |()| results::ok_number(0))
}

fn hard_link(place: &Place, target: &Place) -> Result<(), Failed> {
    let Err(error) = fs::hard_link(&target.path, &place.path) else {
        return Ok(());
    };
    // The system does not say which of the two is missing, so only a failure asks it again.
    let found = fs::symlink_metadata(&target.path);
    let found = found.map_err(|error| target.failed(&error))?;
    if found.is_dir() {
        return Err(target.problem(FileProblem::IsFolder));
    }
    Err(place.not_made(&error))
}

/// `Files.read_link(path)`.
#[must_use]
pub fn read_link(path: u64) -> Pair {
    let work = |place: &Place| link_target(place);
    paths::with_path("read the link", path, work, |to| {
        results::ok_object(text::new(&to))
    })
}

fn link_target(place: &Place) -> Result<String, Failed> {
    let target = fs::read_link(&place.path).map_err(|error| {
        if error.raw_os_error() == Some(libc::EINVAL) {
            let message = "it is not a link".to_owned();
            place.problem(FileProblem::Other(message))
        } else {
            place.failed(&error)
        }
    })?;
    Ok(names::text(target.as_os_str()))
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::{env, process};

    use super::{hard_link, link_target};
    use crate::files::paths::Place;
    use crate::files::problems::FileProblem;

    // [PRG-110]
    #[test]
    fn a_link_is_read_or_made_without_looking_at_it_first() {
        let folder = env::temp_dir().join(format!("asterion-links-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("file");
        fs::write(&file, b"x").unwrap();
        let link = folder.join("link");
        symlink("file", &link).unwrap();
        let link_place =
            Place::of_owned("create the link", link.to_str().unwrap().to_owned()).unwrap();
        let file_place =
            Place::of_owned("create a link to", file.to_str().unwrap().to_owned()).unwrap();
        assert_eq!(link_target(&link_place).unwrap(), "file");
        let normal = Place::of_owned("read the link", file.to_str().unwrap().to_owned()).unwrap();
        let failed = link_target(&normal).unwrap_err();
        assert_eq!(
            failed.problem,
            FileProblem::Other("it is not a link".to_owned())
        );
        let hard = folder.join("hard");
        let hard_place =
            Place::of_owned("create the link", hard.to_str().unwrap().to_owned()).unwrap();
        assert!(hard_link(&hard_place, &file_place).is_ok());
        let dir = folder.join("dir");
        fs::create_dir_all(&dir).unwrap();
        let dir_place =
            Place::of_owned("create a link to", dir.to_str().unwrap().to_owned()).unwrap();
        let other = Place::of_owned(
            "create the link",
            folder.join("other").to_str().unwrap().to_owned(),
        )
        .unwrap();
        let failed = hard_link(&other, &dir_place).unwrap_err();
        assert_eq!(failed.problem, FileProblem::IsFolder);
        let missing = folder.join("missing");
        let missing_place =
            Place::of_owned("create a link to", missing.to_str().unwrap().to_owned()).unwrap();
        let failed = hard_link(&other, &missing_place).unwrap_err();
        assert_eq!(failed.problem, FileProblem::NotFound);
        assert_eq!(failed.path, missing.to_str().unwrap());
        fs::remove_dir_all(folder).unwrap();
    }
}
