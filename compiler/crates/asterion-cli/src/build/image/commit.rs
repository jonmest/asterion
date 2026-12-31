//! The commit that an image is of (PKG-31). An image names it only if the commit has every file
//! that went into the image, so that whoever has the commit knows what is inside.

use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};

use crate::packages::git::Own;
use crate::packages::{lock, manifest, search};
use crate::{disk, program};

/// The state of the repository around a package.
pub(super) enum Commit {
    /// There is no repository, or it has no commit yet.
    None,
    /// The last commit, which has every file.
    Id(String),
    /// The image is of no commit.
    Other(Why),
}

/// Why an image is of no commit.
pub(super) enum Why {
    /// Files of the repository differ from the last one.
    Changed,
    /// The last one does not have these files, for example because Git ignores them.
    Missing(Vec<PathBuf>),
}

impl Display for Why {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the image does not say from which commit it was built, because "
        )?;
        match self {
            Self::Changed => write!(
                f,
                "files of the repository were changed since the last commit"
            ),
            Self::Missing(files) => {
                write!(f, "these files are not in the last commit:")?;
                for file in files {
                    write!(f, "\n  {}", file.display())?;
                }
                Ok(())
            }
        }
    }
}

/// The commit of the repository around `folder`, for an image with the code of `programs` and the
/// files `taken`.
pub(super) fn of(folder: &Path, programs: &[&Path], taken: &[PathBuf]) -> Commit {
    let mut files = taken.to_vec();
    for program in programs {
        files.extend(sources(program));
    }
    // Without Git or a repository, there is no commit to name.
    let found = Own::around(folder).and_then(|own| Ok((own.last_commit()?, own.state(&files)?)));
    match found {
        Err(_) => Commit::None,
        Ok((_, state)) if !state.uncommitted.is_empty() => Commit::Other(Why::Changed),
        Ok((_, state)) if !state.missing.is_empty() => Commit::Other(Why::Missing(state.missing)),
        Ok((id, _)) => Commit::Id(id),
    }
}

/// The files that decide what `program` is: its code and that of the packages it uses, and what
/// says which packages these are. Those from Git are named by their commits in the lock file.
fn sources(program: &Path) -> Vec<PathBuf> {
    // Whoever asks has compiled the program, so its packages can be found.
    let Ok(packages) = search::find(program) else {
        return Vec::new();
    };
    let mut settings = vec![
        packages.lock.join(lock::FILE),
        packages.lock.join(manifest::FILE),
    ];
    let mut files = Vec::new();
    for package in &packages.found {
        let mut fetched = packages.fetched.iter();
        if fetched.any(|other| package.folder.starts_with(&other.checkout)) {
            continue;
        }
        settings.push(package.folder.join(manifest::FILE));
        files.extend(disk::source_files(&program::root(&package.folder)).unwrap_or_default());
    }
    settings.retain(|file| disk::is_file(file));
    files.extend(settings);
    files.sort();
    files.dedup();
    files
}
