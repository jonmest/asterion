//! Fetches a commit of a Git repository into the folder of the user for fetched packages
//! (PKG-13). Nothing from the repository runs.

use std::fmt::{self, Display, Formatter};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::{self, Command};

use crate::disk;
use crate::packages::lock;
use crate::packages::manifest::Commit;

/// Settings for every call of Git: no program that a repository names runs, a link in a
/// repository becomes an ordinary file, so that it cannot point out of its folder, and the ends of
/// lines stay as they are, so that the content is the same on every system. A folder that has the
/// files of a repository in it, and not in `.git`, is none: such files come along when the
/// repository around them is cloned, with settings that its author chose.
const SAFE: [&str; 12] = [
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.symlinks=false",
    "-c",
    "core.autocrlf=false",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "submodule.recurse=false",
    "-c",
    "safe.bareRepository=explicit",
];

/// The only ways to reach a repository. For every other one, Git would run a program. This
/// variable counts more than every setting of Git, also those of the user.
const PROTOCOLS: &str = "http:https:ssh:git:file";

/// What Git reads from its surroundings about another repository.
const OUTSIDE: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
];

/// What Git does with the files of every repository: nothing.
const ATTRIBUTES: &str = "* -filter -text -eol -ident -working-tree-encoding\n";

/// Why a commit cannot be fetched.
#[derive(Debug)]
pub(crate) enum GitError {
    /// Neither `ASTERION_CACHE` nor the folder of the user is known.
    NoCache,
    /// The program `git` is not installed.
    NoGit,
    /// Git failed. The text is what it said.
    Failed(String),
    /// The folder for a commit is a link, not a folder.
    Link(PathBuf),
    /// The repository around a package says that its files are in this folder, elsewhere.
    Elsewhere(PathBuf),
    Disk(io::Error),
}

impl Display for GitError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCache => write!(
                f,
                "there is no folder for downloaded packages: set the environment variable \
                 `ASTERION_CACHE` or `HOME`"
            ),
            Self::NoGit => write!(f, "the program `git` is not installed"),
            Self::Failed(output) => write!(f, "{}", output.trim_end()),
            Self::Link(path) => write!(
                f,
                "{} is a link, not a folder: delete it and build again",
                path.display()
            ),
            Self::Elsewhere(path) => write!(
                f,
                "this is a part of a Git repository in {}, and not a repository of its own",
                path.display()
            ),
            Self::Disk(error) => write!(f, "{error}"),
        }
    }
}

/// The folder with the files of a commit. It is fetched if it is not there yet. Each commit has a
/// folder of its own, so programs that need different commits of a repository do not get in each
/// other's way.
pub(crate) fn checkout(commit: &Commit) -> Result<PathBuf, GitError> {
    let cache = disk::cache().ok_or(GitError::NoCache)?;
    let repository = lock::hash(commit.url.as_bytes());
    let repository = repository.get(..16).unwrap_or(&repository);
    let folder = cache.join("git").join(repository).join(&commit.id);
    if disk::is_link(&folder).map_err(GitError::Disk)? {
        return Err(GitError::Link(folder));
    }
    if disk::is_folder(&folder) {
        return Ok(folder);
    }
    // Another `asterion` may fetch the same commit right now, so each one works in its own
    // folder, and the finished folder gets its name in one step.
    let work = folder.with_extension(format!("{}.tmp", process::id()));
    disk::remove_folder(&work).map_err(GitError::Disk)?;
    disk::create_folder(&work).map_err(GitError::Disk)?;
    let fetched = fetch(commit, &work);
    let finished = fetched.and_then(|()| {
        disk::remove_folder(&work.join(".git")).map_err(GitError::Disk)?;
        match disk::rename(&work, &folder) {
            Err(error) if !disk::is_folder(&folder) => Err(GitError::Disk(error)),
            Ok(()) | Err(_) => Ok(()),
        }
    });
    // After a failure, and if another `asterion` was faster.
    disk::remove_folder(&work).map_err(GitError::Disk)?;
    finished.map(|()| folder)
}

fn fetch(commit: &Commit, work: &Path) -> Result<(), GitError> {
    git(work, &["init", "--quiet", "--template="])?;
    // A repository can name a filter from the settings of the user for its files, which is a
    // program. This file comes before the one of the repository, and turns every such thing off,
    // so that the files are the same on every machine, and no program runs (PKG-10).
    let info = work.join(".git").join("info");
    disk::write(&info.join("attributes"), ATTRIBUTES.as_bytes()).map_err(GitError::Disk)?;
    // Many servers give out a single commit. For the others, everything is fetched.
    let single = [
        "fetch",
        "--quiet",
        "--depth",
        "1",
        "--",
        &commit.url,
        &commit.id,
    ];
    if git(work, &single).is_err() {
        let all = "+refs/*:refs/fetched/*";
        git(work, &["fetch", "--quiet", "--", &commit.url, all])?;
    }
    git(work, &["checkout", "--quiet", "--detach", &commit.id])?;
    Ok(())
}

/// Runs Git in `folder`, and returns what it printed.
pub(super) fn git(folder: &Path, arguments: &[&str]) -> Result<String, GitError> {
    let mut command = command(folder);
    command.args(arguments);
    printed(command)
}

/// Git for the folder `folder`, without anything that starts another program.
pub(super) fn command(folder: &Path) -> Command {
    let mut command = Command::new("git");
    command.args(SAFE).arg("-C").arg(folder);
    // Git fails instead of asking for a password in the middle of a build.
    command.env("GIT_TERMINAL_PROMPT", "0");
    command.env("GIT_ALLOW_PROTOCOL", PROTOCOLS);
    // A repository can say that its missing objects come from another one, and with which program.
    command.env("GIT_NO_LAZY_FETCH", "1");
    // Git may run inside of another call of Git, such as a hook, which tells it where its
    // repository is. The one here is always the folder that it gets.
    for name in OUTSIDE {
        command.env_remove(name);
    }
    command
}

/// Starts Git, and returns what it printed.
pub(super) fn printed(mut command: Command) -> Result<String, GitError> {
    let output = match command.output() {
        Ok(output) => output,
        Err(error) if error.kind() == ErrorKind::NotFound => return Err(GitError::NoGit),
        Err(error) => return Err(GitError::Disk(error)),
    };
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        Err(GitError::Failed(said))
    }
}
