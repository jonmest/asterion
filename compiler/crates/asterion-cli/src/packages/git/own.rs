//! The Git repository around a package of the user. An image names its commit (PKG-31), and
//! `asterion publish` makes a Git tag in it (PKG-25). It can be a clone of what someone else made,
//! so no setting of it that starts a program is used to look at it (PKG-10).

use std::path::{Path, PathBuf};

use crate::disk;
use crate::packages::git::GitError;
use crate::packages::git::commits;
use crate::packages::git::state::{self, State};

/// The repository of a package.
#[derive(Debug)]
pub(crate) struct Own {
    /// The folder of the repository.
    root: PathBuf,
    /// The folder of the package in it, if it is not the repository itself.
    pub(crate) folder: Option<String>,
}

impl Own {
    /// The repository around the folder of a package.
    pub(crate) fn around(package: &Path) -> Result<Self, GitError> {
        let full = disk::full_path(package).map_err(GitError::Disk)?;
        let root = PathBuf::from(run(&full, &["rev-parse", "--show-toplevel"])?);
        let Ok(inside) = full.strip_prefix(&root) else {
            return Err(GitError::Elsewhere(root));
        };
        let parts = inside.iter().map(|part| part.to_string_lossy());
        let folder = parts.collect::<Vec<_>>().join("/");
        Ok(Self {
            root,
            folder: Some(folder).filter(|folder| !folder.is_empty()),
        })
    }

    /// The address of the repository, for a fetch from it.
    pub(crate) fn url(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }

    /// The ID of the last commit.
    pub(crate) fn last_commit(&self) -> Result<String, GitError> {
        run(&self.root, &["rev-parse", "--verify", "HEAD"])
    }

    /// The files that differ from the last commit, as `git status` lists them. Files that Git
    /// ignores are not among them.
    pub(crate) fn uncommitted(&self) -> Result<String, GitError> {
        self.state(&[]).map(|state| state.uncommitted)
    }

    /// How the files of the repository, and `files`, differ from the last commit.
    pub(crate) fn state(&self, files: &[PathBuf]) -> Result<State, GitError> {
        state::of(&self.root, files)
    }

    /// Makes a Git tag with a message. Only `asterion publish` does this, after it ran the tests of
    /// the package. The settings of the user and of the repository can have the Git tag signed.
    pub(crate) fn make_tag(&self, name: &str, commit: &str, message: &str) -> Result<(), GitError> {
        let arguments = [
            "tag",
            "--annotate",
            "--message",
            message,
            "--",
            name,
            commit,
        ];
        run(&self.root, &arguments).map(drop)
    }

    /// The name of the repository that commits are pushed to: `origin`, or the first one.
    pub(crate) fn remote(&self) -> Result<Option<String>, GitError> {
        let names = run(&self.root, &["remote"])?;
        let mut names: Vec<_> = names.lines().collect();
        names.sort_by_key(|name| *name != "origin");
        Ok(names.first().map(|name| (*name).to_owned()))
    }
}

/// Runs Git in `folder`, and returns what it printed, without the end of the last line.
fn run(folder: &Path, arguments: &[&str]) -> Result<String, GitError> {
    commits::git(folder, arguments).map(|text| text.trim_end().to_owned())
}
