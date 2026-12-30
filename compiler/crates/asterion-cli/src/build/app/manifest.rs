//! What `[app]` in the `asterion.toml` of a workspace says (PKG-30).

use std::fmt::{self, Display, Formatter};
use std::path::{Component, Path, PathBuf};

use asterion_spec::SpecRule;
use toml::{Table, Value};

use crate::build;
use crate::build::image::settings;
use crate::disk;
use crate::packages::manifest::{At, FILE, Mistake};
use crate::packages::workspace::{self, WorkspaceError};

/// The keys of `[app]`.
const KEYS: [&str; 5] = ["page", "service", "address", "files", "assets"];

/// An app.
#[derive(Debug)]
pub(crate) struct App {
    /// The folder of the workspace.
    pub(crate) root: PathBuf,
    /// The folder of the package that is the page.
    pub(crate) page: PathBuf,
    /// The folder of the package that is the service.
    pub(crate) service: PathBuf,
    /// The variable of the environment with the address of the service.
    pub(crate) address: String,
    /// The variable of the environment with the folder of the files of the page.
    pub(crate) files: String,
    /// More files and folders of the page, from its folder.
    pub(crate) assets: Vec<String>,
}

/// Why an app cannot be used.
#[derive(Debug)]
pub(crate) enum AppError {
    Workspace(WorkspaceError),
    /// The message about a mistake in `[app]`.
    Mistake(String),
    /// A page without `index.html`.
    NoIndex(PathBuf),
}

/// What is wrong in `[app]`.
enum Problem {
    /// A key that it does not have.
    UnknownKey(String),
    /// A key that is missing, or whose value has another type.
    Value {
        key: &'static str,
        /// What the value has to be.
        needs: &'static str,
    },
    /// A page or a service that is no package of the workspace.
    NoPackage { key: &'static str, name: String },
    /// One package that is both.
    Same(String),
    /// One variable for both the address and the files.
    SameVariable(String),
    /// A file that is outside of the folder of the page, or not there.
    Asset(String),
}

impl App {
    /// Whether the page has the file that its service sends.
    pub(crate) fn check(&self) -> Result<(), AppError> {
        if disk::is_file(&self.page.join("index.html")) {
            return Ok(());
        }
        Err(AppError::NoIndex(self.page.clone()))
    }
}

impl Display for AppError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Workspace(error) => write!(f, "{error}"),
            Self::Mistake(message) => write!(f, "{message}"),
            Self::NoIndex(page) => write!(
                f,
                "{}: the page of an app needs a file `index.html`, which its service sends, \
                 such as this one:\n\n{}",
                page.display(),
                build::page::index_of_app()
            ),
        }
    }
}

impl Problem {
    /// The error about this problem in `file`.
    fn at(&self, file: &Path) -> AppError {
        let keys = |keys: &[&str]| keys.iter().map(ToString::to_string).collect();
        let (at, meant) = match self {
            Self::UnknownKey(key) => {
                let meant = asterion_compile::similar(key, KEYS.map(str::to_owned).into_iter());
                (At::Key(keys(&["app", key])), meant)
            }
            Self::Value { key, .. } | Self::NoPackage { key, .. } => {
                (At::Value(keys(&["app", key])), None)
            }
            Self::Same(_) => (At::Value(keys(&["app", "service"])), None),
            Self::SameVariable(_) => (At::Value(keys(&["app", "files"])), None),
            Self::Asset(name) => (At::Value(keys(&["app", "assets", name])), None),
        };
        let mistake = Mistake {
            rule: SpecRule::PKG_30,
            at,
            message: self.to_string(),
            notes: meant
                .map(|key| format!("did you mean `{key}`?"))
                .into_iter()
                .collect(),
        };
        AppError::Mistake(mistake.in_file(file))
    }
}

impl Display for Problem {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownKey(key) => write!(f, "`{key}` is not a key of `[app]`"),
            Self::Value { key, needs } => write!(f, "`[app]` needs `{key}`: {needs}"),
            Self::NoPackage { key, name } => write!(
                f,
                "the {key} `{name}` is not in `packages` of this workspace"
            ),
            Self::Same(name) => write!(
                f,
                "`{name}` is both the page and the service: make a package for each"
            ),
            Self::SameVariable(name) => write!(
                f,
                "`{name}` is both `address` and `files`: the service needs a variable for each"
            ),
            Self::Asset(name) => write!(
                f,
                "the folder of the page has no `{name}`, which `assets` names"
            ),
        }
    }
}

/// The app whose workspace is in the folder `path`. `None` if there is no `[app]` there.
pub(crate) fn at(path: &Path) -> Result<Option<App>, AppError> {
    let Some(workspace) = workspace::at(path).map_err(AppError::Workspace)? else {
        return Ok(None);
    };
    let file = path.join(FILE);
    let text = disk::read(&file).unwrap_or_default();
    let table = String::from_utf8_lossy(&text).parse::<Table>();
    match table.unwrap_or_default().get("app") {
        None => Ok(None),
        Some(Value::Table(table)) => app(&workspace.root, &file, table).map(Some),
        Some(_) => {
            let needs = "write it as a table, `[app]`";
            Err(Problem::Value { key: "page", needs }.at(&file))
        }
    }
}

/// The app that `table` of `file` describes, in the workspace in `root`.
fn app(root: &Path, file: &Path, table: &Table) -> Result<App, AppError> {
    if let Some(key) = table.keys().find(|key| !KEYS.contains(&key.as_str())) {
        return Err(Problem::UnknownKey(key.clone()).at(file));
    }
    let text = |key, needs| match table.get(key) {
        Some(Value::String(text)) if is_right(key, text) => Ok(text.clone()),
        Some(_) | None => Err(Problem::Value { key, needs }.at(file)),
    };
    let page = text("page", "the package of `packages` that is the page")?;
    let service = text("service", "the package of `packages` that is the service")?;
    let address = text(
        "address",
        "the environment variable from which the service reads its address",
    )?;
    let files = text(
        "files",
        "the environment variable from which the service reads the folder of the page",
    )?;
    if page == service {
        return Err(Problem::Same(page).at(file));
    }
    if address == files {
        return Err(Problem::SameVariable(files).at(file));
    }
    let members = workspace::at(root).map_err(AppError::Workspace)?;
    let members = members.map_or_else(Vec::new, |workspace| workspace.members);
    let member = |key, name: String| {
        let folder = root.join(&name);
        if members.contains(&folder) {
            return Ok(folder);
        }
        Err(Problem::NoPackage { key, name }.at(file))
    };
    let page = member("page", page)?;
    let service = member("service", service)?;
    let assets = assets(file, table, &page)?;
    Ok(App {
        root: root.to_owned(),
        page,
        service,
        address,
        files,
        assets,
    })
}

/// Whether `text` can be the value of `key`: some text, or the name of a variable.
fn is_right(key: &str, text: &str) -> bool {
    match key {
        "address" | "files" => settings::is_variable(text),
        _ => !text.is_empty(),
    }
}

/// The files after `assets`, each of which is in the folder `page`.
fn assets(file: &Path, table: &Table, page: &Path) -> Result<Vec<String>, AppError> {
    let needs = "a list of files and folders in the folder of the page";
    let wrong = || {
        let key = "assets";
        Problem::Value { key, needs }.at(file)
    };
    let named = match table.get("assets") {
        None => return Ok(Vec::new()),
        Some(Value::Array(named)) => named,
        Some(_) => return Err(wrong()),
    };
    let mut assets = Vec::new();
    for name in named {
        let name = name.as_str().ok_or_else(wrong)?;
        let mut parts = Path::new(name).components();
        // One name directly in the folder, so that the first part of a path says what it is.
        let is_name = matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none();
        if !is_name || !matches!(disk::exists(&page.join(name)), Ok(true)) {
            return Err(Problem::Asset(name.to_owned()).at(file));
        }
        assets.push(name.to_owned());
    }
    Ok(assets)
}
