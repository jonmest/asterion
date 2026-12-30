//! Workspaces: several packages that share one `asterion.lock` (PKG-04).

use std::fmt::{self, Display, Formatter};
use std::io::{self, ErrorKind};
use std::iter;
use std::path::{Component, Path, PathBuf};

use asterion_spec::SpecRule;
use toml::{Table, Value};

use crate::disk;
use crate::packages::manifest::{At, FILE, Mistake};

/// A workspace.
#[derive(Debug)]
pub(crate) struct Workspace {
    /// The folder with its `asterion.toml`, and with the `asterion.lock` of all its packages.
    pub(crate) root: PathBuf,
    /// The folders of its packages, in the order of the list.
    pub(crate) members: Vec<PathBuf>,
}

/// Why a workspace cannot be used.
#[derive(Debug)]
pub(crate) enum WorkspaceError {
    Read {
        path: PathBuf,
        error: io::Error,
    },
    /// The message about a mistake in its `asterion.toml`.
    Mistake(String),
    /// Two packages of the workspace need different commits of a package.
    TwoCommits {
        path: PathBuf,
        name: String,
        commits: [String; 2],
    },
}

impl Display for WorkspaceError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Mistake(message) => write!(f, "{message}"),
            Self::TwoCommits {
                path,
                name,
                commits: [one, other],
            } => write!(
                f,
                "{}: the packages of this workspace need `{name}` at two commits, {one} and \
                 {other}. A workspace has one commit of each package: write the same one \
                 everywhere",
                path.display()
            ),
        }
    }
}

/// What is wrong in the file of a workspace.
enum Problem {
    /// The file has more than `[workspace]` and `[app]`.
    Mixed(String),
    /// `[workspace]` has a key that no rule describes.
    UnknownKey(String),
    /// `packages` is missing, or is not a list of texts.
    NoList,
    /// A package that is not a folder inside the workspace.
    Outside(String),
    /// A package that is in the list twice.
    Twice(String),
    /// A package in the list that is below another workspace inside of this one.
    Nested { member: String, inner: PathBuf },
    /// A folder in the list without an `asterion.toml` of a package.
    NoPackage(String),
}

impl Problem {
    /// The error about this problem in `file`.
    fn at(&self, file: &Path) -> WorkspaceError {
        let keys = |keys: &[&str]| keys.iter().map(ToString::to_string).collect();
        let (at, meant) = match self {
            Self::Mixed(key) => {
                let known = ["workspace", "app"].map(str::to_owned).into_iter();
                let meant = asterion_compile::similar(key, known);
                (At::Key(keys(&[key])), meant)
            }
            Self::UnknownKey(key) => {
                let meant = asterion_compile::similar(key, iter::once("packages".to_owned()));
                (At::Key(keys(&["workspace", key])), meant)
            }
            Self::NoList => (At::Key(keys(&["workspace", "packages"])), None),
            Self::Outside(member)
            | Self::Twice(member)
            | Self::Nested { member, .. }
            | Self::NoPackage(member) => {
                (At::Value(keys(&["workspace", "packages", member])), None)
            }
        };
        let mistake = Mistake {
            rule: SpecRule::PKG_04,
            at,
            message: self.to_string(),
            notes: meant
                .map(|key| format!("did you mean `{key}`?"))
                .into_iter()
                .collect(),
        };
        WorkspaceError::Mistake(mistake.in_file(file))
    }
}

impl Display for Problem {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mixed(key) => write!(
                f,
                "a file with `[workspace]` describes no package, so `{key}` cannot be in it: \
                 move the package into a folder of its own"
            ),
            Self::UnknownKey(key) => write!(f, "`{key}` is not a key of `[workspace]`"),
            Self::NoList => write!(
                f,
                "`[workspace]` needs the folders of its packages, such as `packages = [\"shop\", \
                 \"shop_api\"]`"
            ),
            Self::Outside(member) => write!(
                f,
                "the package `{member}` has to be a folder inside the workspace, without `..`"
            ),
            Self::Nested { member, inner } => write!(
                f,
                "the package `{member}` is inside of another workspace, {}, and a package belongs \
                 to the nearest workspace above it: list it there, or move it",
                inner.display()
            ),
            Self::Twice(member) => write!(f, "the package `{member}` is in the list twice"),
            Self::NoPackage(member) => {
                write!(f, "the folder `{member}` has no `{FILE}` of a package")
            }
        }
    }
}

/// The content of this file, if it has `[workspace]`. `None` if the file is not there, or is the
/// file of a package.
fn table(file: &Path) -> Result<Option<Table>, WorkspaceError> {
    let failed = |error| WorkspaceError::Read {
        path: file.to_owned(),
        error,
    };
    let bytes = match disk::read(file) {
        Ok(bytes) => bytes,
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(None);
        }
        Err(error) => return Err(failed(error)),
    };
    let text = String::from_utf8(bytes)
        .map_err(|error| failed(io::Error::new(ErrorKind::InvalidData, error)))?;
    // A file that is not TOML is reported where it is read as the file of a package.
    let Ok(table) = text.parse::<Table>() else {
        return Ok(None);
    };
    Ok(Some(table).filter(|table| table.contains_key("workspace")))
}

/// The texts in the list of a workspace, also if the file has mistakes.
pub(crate) fn named(table: &Table) -> Vec<&str> {
    let packages = table
        .get("workspace")
        .and_then(|workspace| workspace.get("packages"));
    let packages = packages.and_then(Value::as_array).into_iter().flatten();
    packages.filter_map(Value::as_str).collect()
}

/// The folders that `[workspace]` in this file lists. `None` if the file is not there, or is the
/// file of a package.
fn listed(file: &Path) -> Result<Option<Vec<String>>, WorkspaceError> {
    let Some(table) = table(file)? else {
        return Ok(None);
    };
    let Some(workspace) = table.get("workspace") else {
        return Ok(None);
    };
    if let Some(key) = table
        .keys()
        .find(|key| !["workspace", "app"].contains(&key.as_str()))
    {
        return Err(Problem::Mixed(key.clone()).at(file));
    }
    let no_list = || Problem::NoList.at(file);
    let Value::Table(workspace) = workspace else {
        return Err(no_list());
    };
    if let Some(key) = workspace.keys().find(|key| *key != "packages") {
        return Err(Problem::UnknownKey(key.clone()).at(file));
    }
    let Some(Value::Array(packages)) = workspace.get("packages") else {
        return Err(no_list());
    };
    let mut members = Vec::new();
    for package in packages {
        let Value::String(member) = package else {
            return Err(no_list());
        };
        members.push(member.clone());
    }
    Ok(Some(members))
}

/// Whether the text is a folder below the workspace.
fn is_inside(member: &str) -> bool {
    let mut parts = Path::new(member).components();
    let is_name = |part| matches!(part, Component::Normal(_));
    !member.is_empty() && parts.all(is_name)
}

/// The workspace whose file is in `folder`. `None` if there is no such file there.
pub(crate) fn at(folder: &Path) -> Result<Option<Workspace>, WorkspaceError> {
    let file = folder.join(FILE);
    let Some(listed) = listed(&file)? else {
        return Ok(None);
    };
    let root = disk::full_path(folder).unwrap_or_else(|_| folder.to_owned());
    let mut members = Vec::new();
    let mut seen = Vec::new();
    for member in listed {
        let inside = folder.join(&member);
        if !is_inside(&member) {
            return Err(Problem::Outside(member).at(&file));
        }
        let Ok(full) = disk::full_path(&inside) else {
            return Err(Problem::NoPackage(member).at(&file));
        };
        // A link could lead out of the workspace, to a package with another `asterion.lock`.
        // Nothing is read there.
        if !full.starts_with(&root) {
            return Err(Problem::Outside(member).at(&file));
        }
        if listed_in(&inside)?.is_some() || !disk::is_file(&inside.join(FILE)) {
            return Err(Problem::NoPackage(member).at(&file));
        }
        if seen.contains(&full) {
            return Err(Problem::Twice(member).at(&file));
        }
        if let Some(inner) = between(&root, &full) {
            return Err(Problem::Nested { member, inner }.at(&file));
        }
        seen.push(full);
        members.push(inside);
    }
    Ok(Some(Workspace {
        root: folder.to_owned(),
        members,
    }))
}

fn listed_in(folder: &Path) -> Result<Option<Vec<String>>, WorkspaceError> {
    listed(&folder.join(FILE))
}

/// The folder of a workspace between the workspace in `root` and its package in `member`, if
/// there is one. The package would belong to that one, and use its `asterion.lock`. Both paths
/// are without links, and the result is inside `root`.
fn between(root: &Path, member: &Path) -> Option<PathBuf> {
    let above = member.ancestors().skip(1);
    let mut inner = above.take_while(|inner| *inner != root);
    let has_workspace = |inner: &&Path| matches!(table(&inner.join(FILE)), Ok(Some(_)));
    let inner = inner.find(has_workspace)?;
    Some(inner.strip_prefix(root).unwrap_or(inner).to_owned())
}

/// The workspace that the package in the folder `path` belongs to: the nearest folder above it
/// with a workspace. `None` if that one does not list the package, or if there is none.
fn above(path: &Path) -> Result<Option<Workspace>, WorkspaceError> {
    let Ok(full) = disk::full_path(path) else {
        return Ok(None);
    };
    for folder in full.ancestors().skip(1) {
        // A file further up that cannot be read says nothing about this package.
        let Ok(Some(table)) = table(&folder.join(FILE)) else {
            continue;
        };
        let is_this = |member: &&str| {
            let member = disk::full_path(&folder.join(member));
            member.is_ok_and(|member| member == full)
        };
        // Only a workspace that lists the package is checked: a mistake in another one does not
        // concern it.
        if !named(&table).iter().any(is_this) {
            return Ok(None);
        }
        return at(folder);
    }
    Ok(None)
}

/// The folder with the `asterion.lock` for the program at `path`: its workspace, or itself.
pub(crate) fn lock_folder(path: &Path) -> Result<PathBuf, WorkspaceError> {
    if let Some(workspace) = at(path)? {
        return Ok(workspace.root);
    }
    Ok(above(path)?.map_or_else(|| path.to_owned(), |workspace| workspace.root))
}

/// The programs that a command for `path` is about: the packages of the workspace there, or
/// `path` itself.
pub(crate) fn programs(path: &Path) -> Result<Vec<PathBuf>, WorkspaceError> {
    Ok(at(path)?.map_or_else(|| vec![path.to_owned()], |workspace| workspace.members))
}

/// All packages that share an `asterion.lock` with the program at `path`, itself included.
pub(crate) fn sharing(path: &Path) -> Result<Vec<PathBuf>, WorkspaceError> {
    if let Some(workspace) = at(path)? {
        return Ok(workspace.members);
    }
    Ok(above(path)?.map_or_else(|| vec![path.to_owned()], |workspace| workspace.members))
}
