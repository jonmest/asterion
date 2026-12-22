//! What differs from the last commit of a repository that anyone can have made. `git status` starts
//! programs that the settings of a repository name, such as filters, and there is no list of such
//! settings that stays complete. So it runs with a Git folder of our own, which has no settings,
//! and takes only the objects of the repository.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process;

use crate::disk;
use crate::packages::git::commits;
use crate::packages::git::{GitError, Own};

/// What Git does with the files: no filter changes them, whatever the settings of the user say.
const ATTRIBUTES: &str = "* -filter\n";

/// The settings of a repository that say how its files are on this disk. None of them starts a
/// program.
const HARMLESS: &str = "^core\\.(autocrlf|eol|filemode|ignorecase|symlinks)$";

/// How files differ from the last commit of a repository.
#[derive(Debug)]
pub(crate) struct State {
    /// The files that differ, as `git status` lists them. Files that Git ignores are not among
    /// them.
    pub(crate) uncommitted: String,
    /// Those of the files that were asked for that the commit does not have, such as files that
    /// Git ignores.
    pub(crate) missing: Vec<PathBuf>,
}

/// A Git folder of our own for the files of a repository.
struct View<'repository> {
    /// The folder of the repository.
    root: &'repository Path,
    folder: PathBuf,
    /// The folder with the objects of the repository.
    objects: PathBuf,
    /// Settings as `name=value`.
    settings: Vec<String>,
}

impl<'repository> View<'repository> {
    /// Fills `folder`, which is empty, for the repository in `root`.
    fn new(root: &'repository Path, folder: PathBuf) -> Result<Self, GitError> {
        let places = ["objects", "info/exclude"].map(|name| {
            let arguments = ["rev-parse", "--path-format=absolute", "--git-path", name];
            let place = commits::git(root, &arguments)?;
            Ok(PathBuf::from(place.trim_end_matches('\n')))
        });
        let [objects, exclude] = places;
        let commit = commits::git(root, &["rev-parse", "--verify", "HEAD"])?;
        let commit = commit.trim_end();
        let write = |name: &str, content: &[u8]| {
            disk::write(&folder.join(name), content).map_err(GitError::Disk)
        };
        // A commit with a long ID has the other form of repository.
        let config = if commit.len() == 64 {
            "[core]\nrepositoryformatversion = 1\n[extensions]\nobjectformat = sha256\n"
        } else {
            "[core]\nrepositoryformatversion = 0\n"
        };
        write("config", config.as_bytes())?;
        write("HEAD", format!("{commit}\n").as_bytes())?;
        write("info/attributes", ATTRIBUTES.as_bytes())?;
        write("info/exclude", &disk::read(&exclude?).unwrap_or_default())?;
        disk::create_folder(&folder.join("refs")).map_err(GitError::Disk)?;
        let settings = ["config", "--null", "--show-scope", "--get-regexp", HARMLESS];
        // Git fails if there are none.
        let settings = commits::git(root, &settings).unwrap_or_default();
        let view = Self {
            root,
            folder,
            objects: objects?,
            settings: kept(&settings),
        };
        view.git(&["read-tree", commit])?;
        Ok(view)
    }

    /// Runs Git with this folder.
    fn git(&self, arguments: &[&str]) -> Result<String, GitError> {
        let mut command = commits::command(self.root);
        for setting in &self.settings {
            command.arg("-c").arg(setting);
        }
        command.arg("--git-dir").arg(&self.folder);
        command.arg("--work-tree").arg(self.root).args(arguments);
        command.env("GIT_OBJECT_DIRECTORY", &self.objects);
        commits::printed(command)
    }

    /// See [`State::uncommitted`].
    fn uncommitted(&self) -> Result<String, GitError> {
        // Without the last option, Git would run in each repository inside, with its settings.
        let status = self.git(&[
            "status",
            "--porcelain",
            "--untracked-files=normal",
            "--ignore-submodules=dirty",
        ])?;
        let mut lines: Vec<_> = status.lines().map(str::to_owned).collect();
        let files = self.git(&["ls-files", "--stage", "-z"])?;
        for file in files.split_terminator('\0') {
            if let Some((_, name)) = file.split_once('\t')
                && file.starts_with("160000 ")
                && is_inside_changed(&self.root.join(name))?
            {
                lines.push(format!(" M {name}"));
            }
        }
        Ok(lines.join("\n"))
    }

    /// See [`State::missing`]. For a link, the commit has to have it and what it leads to.
    fn missing(&self, files: &[PathBuf]) -> Result<Vec<PathBuf>, GitError> {
        let known = self.git(&["ls-files", "-z"])?;
        let known: BTreeSet<_> = known.split_terminator('\0').map(Path::new).collect();
        let is_known = |file: &Path| {
            let inside = file.strip_prefix(self.root);
            inside.is_ok_and(|inside| known.contains(inside))
        };
        let is_missing = |file: &&PathBuf| {
            let folder = file.parent().map(disk::full_path);
            let itself = folder.and_then(Result::ok).zip(file.file_name());
            let itself = itself.map(|(folder, name)| folder.join(name));
            let paths = [itself, disk::full_path(file).ok()];
            !paths
                .iter()
                .all(|path| path.as_deref().is_some_and(is_known))
        };
        Ok(files.iter().filter(is_missing).cloned().collect())
    }
}

/// Whether files of the repository in `folder`, which is inside of this one, differ from its
/// last commit.
fn is_inside_changed(folder: &Path) -> Result<bool, GitError> {
    if !disk::exists(&folder.join(".git")).map_err(GitError::Disk)? {
        // It was not fetched, so its folder is empty or missing.
        let files = disk::all_files(folder);
        return Ok(files.is_ok_and(|files| !files.is_empty()));
    }
    let own = Own::around(folder)?;
    let is_there = own.url() == folder.to_string_lossy();
    Ok(!is_there || !own.uncommitted()?.is_empty())
}

/// Reads what `git config --show-scope` prints: where a setting is from, its name, and its value.
/// What our own call of Git set is left out.
fn kept(settings: &str) -> Vec<String> {
    // Git takes a link in the files for a link unless a setting says that the disk has none.
    let mut kept = vec!["core.symlinks=true".to_owned()];
    let mut parts = settings.split_terminator('\0');
    while let (Some(from), Some(setting)) = (parts.next(), parts.next()) {
        if from != "command" {
            kept.push(setting.replacen('\n', "=", 1));
        }
    }
    kept
}

/// How the files of the repository in `root`, and `files`, differ from its last commit.
pub(super) fn of(root: &Path, files: &[PathBuf]) -> Result<State, GitError> {
    let folder = temporary_folder()?;
    let state = View::new(root, folder.clone()).and_then(|view| {
        Ok(State {
            uncommitted: view.uncommitted()?,
            missing: view.missing(files)?,
        })
    });
    disk::remove_folder(&folder).map_err(GitError::Disk)?;
    state
}

/// A new folder in the one of the system for files that are needed only for a short time.
fn temporary_folder() -> Result<PathBuf, GitError> {
    let mut number = 0_u32;
    loop {
        let folder = disk::temporary_path(&format!("asterion-git-{}-{number}", process::id()));
        match disk::create_new_folder(&folder) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(GitError::Disk(error)),
            Ok(()) => return Ok(folder),
        }
    }
}
