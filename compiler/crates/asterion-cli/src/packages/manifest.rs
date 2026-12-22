//! What `asterion.toml` says about a package (PKG-01).

use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};
use std::path::{Component, Path};

use asterion_compile::{Layer, PackageTargets};
use toml::de::Error;

use crate::packages::layers;
use crate::packages::search::targets;
use crate::packages::version::{Requirement, Version};
use toml::{Table, Value};

/// The name of the file.
pub(crate) const FILE: &str = "asterion.toml";

/// Keys of rules that are not part of the language yet.
const LATER: [&str; 1] = ["asterion"];

/// The content of an `asterion.toml`.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Manifest {
    pub(crate) name: String,
    pub(crate) version: Option<Version>,
    pub(crate) dependencies: Vec<Dependency>,
    /// The dependencies that only test files may import (PKG-18).
    pub(crate) dev_dependencies: Vec<Dependency>,
    /// The packages under `[trust]` that may contain foreign code (PKG-11).
    pub(crate) trusted: Vec<String>,
    /// The layers of the package (PKG-09).
    pub(crate) layers: Vec<Layer>,
    /// What the package is compiled for, if the file says it (PKG-03).
    pub(crate) targets: Option<PackageTargets>,
}

/// A line of `[dependencies]`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Dependency {
    pub(crate) name: String,
    pub(crate) source: Source,
}

/// Where a dependency comes from (PKG-13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Source {
    /// A folder, from the folder of the file.
    Path(String),
    /// A commit of a Git repository.
    Git(Commit),
    /// A version that a Git tag of a repository names.
    Version(Versioned),
}

/// The versions of a package in a Git repository that another package asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Versioned {
    /// The address of the repository.
    pub(crate) url: String,
    /// The folder of the package in the repository, if it is not the repository itself: names
    /// with `/` between them.
    pub(crate) folder: Option<String>,
    pub(crate) version: Requirement,
}

/// A commit of a Git repository, and a package in it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Commit {
    /// The address of the repository.
    pub(crate) url: String,
    /// The full ID of the commit.
    pub(crate) id: String,
    /// The folder of the package in the repository, if it is not the repository itself.
    pub(crate) folder: Option<String>,
}

/// Why an `asterion.toml` cannot be used.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ManifestError {
    /// It is not TOML. The text says where and why.
    Syntax(String),
    /// A key of a rule that is not part of the language yet.
    NotYet(String),
    UnknownKey(String),
    /// A name in `targets` that is no target, or no name at all (PKG-03).
    Target(String),
    /// `browser_modules` in a package that is not for both targets (PKG-03).
    BrowserModules,
    /// The file of a workspace, where the file of a package is needed (PKG-04).
    Workspace,
    NoName,
    /// A name that does not follow the rules for names of modules (PKG-02).
    Name(String),
    /// A `version` of a package that is not three numbers.
    Number(String),
    /// A dependency that is only a version, without the repository that has it.
    Version(String),
    /// A `version` of a dependency that is not one to three numbers.
    Asked {
        name: String,
        version: String,
    },
    /// A dependency that is neither a path nor a commit.
    NoPath(String),
    /// A dependency from Git without the full ID of a commit, or with an address that Git would
    /// read as something else.
    Commit(String),
    /// The `path` of a dependency from Git that is not a relative path inside the repository.
    GitPath(String),
    /// A package that is both a dependency and a dependency for tests.
    Twice(String),
    /// A key whose value has the wrong type.
    Value(String),
    /// A layer in `uses` that the package does not declare (PKG-09).
    UnknownLayer {
        /// The layer that has `uses`.
        layer: String,
        /// The name in `uses`.
        uses: String,
    },
    /// A name in `packages` that is not a dependency (PKG-09).
    NotDependency {
        /// The layer that has `packages`.
        layer: String,
        /// The name in `packages`.
        package: String,
    },
    /// Two layers that cover the same module, or one inside another (PKG-09).
    OverlappingModules {
        /// One of the layers.
        layer: String,
        /// Its module.
        module: String,
        /// The other layer.
        other_layer: String,
        /// Its module.
        other_module: String,
    },
}

impl Display for ManifestError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(problem) => write!(f, "{}", problem.trim_end()),
            Self::NotYet(key) => write!(f, "`{key}` is not supported yet"),
            Self::UnknownKey(key) => write!(f, "`{key}` is not a key of `{FILE}`"),
            Self::Target(name) => not_a_target(f, name),
            Self::BrowserModules => browser_modules(f),
            Self::Workspace => write!(
                f,
                "this file describes a workspace, not a package: name one of its packages"
            ),
            Self::NoName => write!(
                f,
                "a package needs a name: `[package]` with `name = \"...\"`"
            ),
            Self::Name(name) => write!(
                f,
                "`{name}` cannot be the name of a package: a name starts with a small letter or \
                 `_`, goes on with letters, digits, and `_`, and is not a keyword, `_`, or `std`"
            ),
            Self::Number(version) => write!(
                f,
                "`{version}` cannot be the version of a package: a version is three numbers, \
                 such as `1.4.0`, and optionally a tag, such as `1.4.0-beta.1`"
            ),
            Self::Version(name) => write!(
                f,
                "a version needs the repository that has it: write `{name} = {{ git = \"...\", \
                 version = \"...\" }}`"
            ),
            Self::Asked { name, version } => write!(
                f,
                "the dependency `{name}` cannot ask for the version `{version}`: write one to \
                 three numbers, such as `2.1`, which means 2.1.0 or a later version that is \
                 compatible with it. Before 1.0.0, two numbers are needed, such as `0.4`"
            ),
            Self::NoPath(name) => write!(
                f,
                "the dependency `{name}` needs `{{ path = \"...\" }}`, `{{ git = \"...\", version \
                 = \"...\" }}`, or `{{ git = \"...\", commit = \"...\" }}`"
            ),
            Self::Commit(name) => write!(
                f,
                "the dependency `{name}` needs the address of a repository after `git`, and \
                 either `version` or `commit`. After `commit` comes the full ID of a commit: 40 \
                 or 64 of the characters `0` to `9` and `a` to `f`"
            ),
            Self::GitPath(name) => write!(
                f,
                "the dependency `{name}` needs `path` to be a relative path inside the repository, \
                 without `..`"
            ),
            Self::Twice(name) => write!(
                f,
                "`{name}` is in `[dependencies]` and in `[dev_dependencies]`: remove one of them"
            ),
            Self::Value(key) => write!(f, "`{key}` has a value of the wrong type"),
            Self::UnknownLayer { layer, uses } => unknown_layer(f, layer, uses),
            Self::NotDependency { layer, package } => not_dependency(f, layer, package),
            Self::OverlappingModules { .. } => overlap(f, self),
        }
    }
}

/// Writes the error about `targets` with a value that it cannot have, which is empty if it is no text.
fn not_a_target(f: &mut Formatter<'_>, name: &str) -> fmt::Result {
    if name == "node" {
        f.write_str("Node is not a target: a service is a native program. ")?;
    } else if !name.is_empty() {
        write!(f, "`{name}` is not a target. ")?;
    }
    write!(
        f,
        "`targets` is `[\"native\"]`, `[\"browser\"]`, or `[\"native\", \"browser\"]`"
    )
}

/// Writes the error about `browser_modules` in a package that is not for both targets.
fn browser_modules(f: &mut Formatter<'_>) -> fmt::Result {
    write!(
        f,
        "`browser_modules` is for a package that is for both targets: write `targets = \
         [\"native\", \"browser\"]` too, or leave it out"
    )
}

/// Writes the error about a layer in `uses` that does not exist.
fn unknown_layer(f: &mut Formatter<'_>, layer: &str, uses: &str) -> fmt::Result {
    write!(
        f,
        "the layer `{layer}` uses `{uses}`, but there is no layer called `{uses}`: add it under \
         `[layers]` in `{FILE}` or remove it from `uses`"
    )
}

/// Writes the error about a name in `packages` that is not a dependency.
fn not_dependency(f: &mut Formatter<'_>, layer: &str, package: &str) -> fmt::Result {
    write!(
        f,
        "the layer `{layer}` lists `{package}` in `packages`, but `{package}` is not a \
         dependency: add it under `[dependencies]` in `{FILE}` or remove it from `packages`"
    )
}

/// Writes the error about two layers that cover the same modules.
fn overlap(f: &mut Formatter<'_>, error: &ManifestError) -> fmt::Result {
    let ManifestError::OverlappingModules {
        layer,
        module,
        other_layer,
        other_module,
    } = error
    else {
        return Ok(());
    };
    if module == other_module {
        write!(
            f,
            "the module `{module}` is in the layers `{other_layer}` and `{layer}`: a module can \
             only be in one layer"
        )
    } else {
        write!(
            f,
            "the module `{module}` of the layer `{layer}` lies inside `{other_module}` of the \
             layer `{other_layer}`: a module can only be in one layer"
        )
    }
}

/// Reads the text of an `asterion.toml`.
pub(crate) fn parse(text: &str) -> Result<Manifest, ManifestError> {
    let table: Table = text
        .parse()
        .map_err(|error: Error| ManifestError::Syntax(error.to_string()))?;
    if table.contains_key("workspace") {
        return Err(ManifestError::Workspace);
    }
    only_keys(
        &table,
        &[
            "package",
            "dependencies",
            "dev_dependencies",
            "trust",
            "layers",
        ],
    )?;
    let package = section(&table, "package")?.ok_or(ManifestError::NoName)?;
    let [targets, browser_modules] = targets::KEYS;
    only_keys(package, &["name", "version", targets, browser_modules])?;
    let version = match package.get("version") {
        Some(Value::String(text)) => {
            let wrong = || ManifestError::Number(text.clone());
            Some(Version::parse(text).ok_or_else(wrong)?)
        }
        Some(_) => return Err(ManifestError::Value("version".to_owned())),
        None => None,
    };
    let name = match package.get("name") {
        Some(Value::String(name)) => name.clone(),
        Some(_) => return Err(ManifestError::Value("name".to_owned())),
        None => return Err(ManifestError::NoName),
    };
    check_name(&name)?;
    let dependencies = listed(&table, "dependencies")?;
    let dev_dependencies = listed(&table, "dev_dependencies")?;
    let mut names = dependencies.iter().map(|dependency| &dependency.name);
    let twice = names.find(|name| dev_dependencies.iter().any(|other| other.name == **name));
    if let Some(name) = twice {
        return Err(ManifestError::Twice(name.clone()));
    }
    let dependencies_of_package: BTreeSet<String> = dependencies
        .iter()
        .chain(&dev_dependencies)
        .map(|dependency| dependency.name.clone())
        .collect();
    let layers = layers::parse(&table, &dependencies_of_package)?;
    Ok(Manifest {
        name,
        version,
        dependencies,
        dev_dependencies,
        trusted: trusted(&table)?,
        layers,
        targets: targets::parse(package)?,
    })
}

/// The dependencies in the table `key`.
fn listed(table: &Table, key: &str) -> Result<Vec<Dependency>, ManifestError> {
    let mut dependencies = Vec::new();
    for (name, value) in section(table, key)?.into_iter().flatten() {
        check_name(name)?;
        dependencies.push(Dependency {
            name: name.clone(),
            source: source(name, value)?,
        });
    }
    Ok(dependencies)
}

/// The names after `foreign` under `[trust]`.
fn trusted(table: &Table) -> Result<Vec<String>, ManifestError> {
    let Some(trust) = section(table, "trust")? else {
        return Ok(Vec::new());
    };
    only_keys(trust, &["foreign"])?;
    let wrong = || ManifestError::Value("foreign".to_owned());
    let names = match trust.get("foreign") {
        Some(Value::Array(names)) => names,
        Some(_) => return Err(wrong()),
        None => return Ok(Vec::new()),
    };
    let names = names.iter().map(|name| match name {
        Value::String(name) => Ok(name.clone()),
        Value::Integer(_)
        | Value::Float(_)
        | Value::Boolean(_)
        | Value::Datetime(_)
        | Value::Array(_)
        | Value::Table(_) => Err(wrong()),
    });
    names.collect()
}

/// The table `key`, if it is there.
fn section<'table>(
    table: &'table Table,
    key: &str,
) -> Result<Option<&'table Table>, ManifestError> {
    match table.get(key) {
        Some(Value::Table(section)) => Ok(Some(section)),
        Some(_) => Err(ManifestError::Value(key.to_owned())),
        None => Ok(None),
    }
}

fn only_keys(table: &Table, allowed: &[&str]) -> Result<(), ManifestError> {
    for key in table.keys() {
        if allowed.contains(&key.as_str()) {
            continue;
        }
        return Err(if LATER.contains(&key.as_str()) {
            ManifestError::NotYet(key.clone())
        } else {
            ManifestError::UnknownKey(key.clone())
        });
    }
    Ok(())
}

/// Where a dependency comes from.
fn source(name: &str, value: &Value) -> Result<Source, ManifestError> {
    let table = match value {
        Value::Table(table) => table,
        Value::String(_) => return Err(ManifestError::Version(name.to_owned())),
        Value::Integer(_)
        | Value::Float(_)
        | Value::Boolean(_)
        | Value::Datetime(_)
        | Value::Array(_) => return Err(ManifestError::NoPath(name.to_owned())),
    };
    only_keys(table, &["path", "git", "version", "commit"])?;
    let text = |key: &str| match table.get(key) {
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(ManifestError::Value(key.to_owned())),
        None => Ok(None),
    };
    let (version, commit) = (text("version")?, text("commit")?);
    match (text("git")?, text("path")?) {
        (None, Some(path)) if version.is_none() && commit.is_none() => Ok(Source::Path(path)),
        (None, _) if commit.is_none() => Err(ManifestError::NoPath(name.to_owned())),
        (Some(url), folder) if is_address(&url) => {
            if folder
                .as_deref()
                .is_some_and(|path| !is_inside_repository(path))
            {
                return Err(ManifestError::GitPath(name.to_owned()));
            }
            match (version, commit) {
                (Some(version), None) => Ok(Source::Version(Versioned {
                    url,
                    folder: folder.as_deref().and_then(plain_folder),
                    version: requirement(name, version)?,
                })),
                (None, Some(id)) if is_commit(&id) => Ok(Source::Git(Commit { url, id, folder })),
                (Some(_) | None, _) => Err(ManifestError::Commit(name.to_owned())),
            }
        }
        (Some(_) | None, _) => Err(ManifestError::Commit(name.to_owned())),
    }
}

/// The versions that a dependency asks for.
fn requirement(name: &str, version: String) -> Result<Requirement, ManifestError> {
    Requirement::parse(&version).ok_or_else(|| ManifestError::Asked {
        name: name.to_owned(),
        version,
    })
}

/// A folder in a repository as names with `/` between them. `None` for the repository itself.
fn plain_folder(folder: &str) -> Option<String> {
    let parts = Path::new(folder).components();
    let names = parts.filter(|part| matches!(part, Component::Normal(_)));
    let names: Vec<_> = names
        .map(|name| name.as_os_str().to_string_lossy())
        .collect();
    (!names.is_empty()).then(|| names.join("/"))
}

/// Whether Git reads the text as the address of a repository, and not as an option or a remote
/// helper such as `ext::`.
pub(crate) fn is_address(url: &str) -> bool {
    // Git reads `name::rest` as the program `git-remote-name`.
    let names_program = url.split_once("::").is_some_and(|(name, _)| {
        let is_part = |letter: char| letter.is_ascii_alphanumeric() || "+-._".contains(letter);
        !name.is_empty() && name.chars().all(is_part)
    });
    !url.is_empty() && !url.starts_with('-') && !names_program
}

/// Whether a `path` of a dependency from Git is relative and stays inside the repository.
pub(crate) fn is_inside_repository(path: &str) -> bool {
    Path::new(path).components().all(is_relative_part)
}

/// Whether a part of a path does not go above its start.
fn is_relative_part(part: Component<'_>) -> bool {
    match part {
        Component::Normal(_) | Component::CurDir => true,
        Component::ParentDir | Component::RootDir | Component::Prefix(_) => false,
    }
}

/// Whether the text is the full ID of a commit, which always means the same content. A branch or
/// a short ID could mean something else tomorrow.
pub(crate) fn is_commit(id: &str) -> bool {
    let is_hex = |character: char| character.is_ascii_digit() || ('a'..='f').contains(&character);
    matches!(id.len(), 40 | 64) && id.chars().all(is_hex)
}

/// Names of packages follow the rules for names of modules (PKG-02). `std` is the standard library.
pub(crate) fn check_name(name: &str) -> Result<(), ManifestError> {
    let mut characters = name.chars();
    let starts_well = characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first == '_');
    let goes_on_well = characters.all(|other| other.is_ascii_alphanumeric() || other == '_');
    // An import could not name a package that is called like a keyword.
    let is_free = name != "std" && name != "_" && !asterion_compile::is_keyword(name);
    if starts_well && goes_on_well && is_free {
        Ok(())
    } else {
        Err(ManifestError::Name(name.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::{Commit, Dependency, Manifest, ManifestError, Source, Versioned, parse};
    use crate::packages::version::Requirement;

    // [PKG-01]
    #[test]
    fn a_name_and_dependencies_by_path() {
        let text =
            "[package]\nname = \"shop\"\n\n[dependencies]\nshop_api = { path = \"../shop_api\" }\n";
        let expected = Manifest {
            name: "shop".to_owned(),
            version: None,
            dependencies: vec![Dependency {
                name: "shop_api".to_owned(),
                source: Source::Path("../shop_api".to_owned()),
            }],
            dev_dependencies: Vec::new(),
            trusted: Vec::new(),
            layers: Vec::new(),
            targets: None,
        };
        assert_eq!(parse(text), Ok(expected));
    }

    // [PKG-01]
    #[test]
    fn what_is_not_part_of_the_language_yet_is_an_error() {
        let later = |key: &str| Err(ManifestError::NotYet(key.to_owned()));
        let package = "[package]\nname = \"shop\"\n";
        assert_eq!(
            parse(&format!("{package}asterion = \"1.0\"\n")),
            later("asterion")
        );
        assert_eq!(
            parse(&format!("{package}[dependencies]\npostgres = \"2.1\"\n")),
            Err(ManifestError::Version("postgres".to_owned()))
        );
        assert_eq!(
            parse(&format!("{package}[colors]\n")),
            Err(ManifestError::UnknownKey("colors".to_owned()))
        );
        assert_eq!(parse("[dependencies]\n"), Err(ManifestError::NoName));
        assert!(matches!(parse("[package\n"), Err(ManifestError::Syntax(_))));
    }

    // [PKG-01]
    #[test]
    fn a_package_can_have_a_version() {
        let version = |text: &str| {
            parse(&format!("[package]\nname = \"shop\"\nversion = {text}\n"))
                .map(|file| file.version.map(|version| version.to_string()))
        };
        assert_eq!(version("\"1.4.0\""), Ok(Some("1.4.0".to_owned())));
        assert_eq!(
            version("\"1.4\""),
            Err(ManifestError::Number("1.4".to_owned()))
        );
        assert_eq!(
            version("1"),
            Err(ManifestError::Value("version".to_owned()))
        );
    }

    // [PKG-18]
    #[test]
    fn dependencies_for_tests_are_listed_on_their_own() {
        let package = "[package]\nname = \"shop\"\n";
        let file = parse(&format!(
            "{package}[dev_dependencies]\nfake_clock = {{ path = \"../fake_clock\" }}\n"
        ));
        let file = file.unwrap();
        assert_eq!(file.dependencies, []);
        assert_eq!(file.dev_dependencies.len(), 1);
        let both = "[dependencies]\na = { path = \"../a\" }\n[dev_dependencies]\na = { path = \"../a\" }\n";
        assert_eq!(
            parse(&format!("{package}{both}")),
            Err(ManifestError::Twice("a".to_owned()))
        );
    }

    // [PKG-13]
    #[test]
    fn a_dependency_from_git_needs_a_full_commit() {
        let id = "4f2a9c0d".repeat(5);
        let dependency = |text: &str| {
            let text = format!("[package]\nname = \"shop\"\n[dependencies]\njson = {{ {text} }}\n");
            parse(&text).map(|file| file.dependencies)
        };
        let commit = |folder: Option<&str>| {
            Ok(vec![Dependency {
                name: "json".to_owned(),
                source: Source::Git(Commit {
                    url: "https://example.com/json.git".to_owned(),
                    id: id.clone(),
                    folder: folder.map(str::to_owned),
                }),
            }])
        };
        let git = "git = \"https://example.com/json.git\"";
        assert_eq!(
            dependency(&format!("{git}, commit = \"{id}\"")),
            commit(None)
        );
        assert_eq!(
            dependency(&format!(
                "{git}, commit = \"{id}\", path = \"packages/json\""
            )),
            commit(Some("packages/json"))
        );
        let wrong = Err(ManifestError::Commit("json".to_owned()));
        assert_eq!(dependency(git), wrong);
        assert_eq!(dependency(&format!("{git}, commit = \"main\"")), wrong);
        assert_eq!(dependency(&format!("{git}, commit = \"4f2a9c0\"")), wrong);
        assert_eq!(dependency(&format!("commit = \"{id}\"")), wrong);
        assert_eq!(
            dependency(&format!("git = \"--upload-pack=x\", commit = \"{id}\"")),
            wrong
        );
        for address in [
            "ext::sh -c touch ran",
            "hg::https://example.com/json",
            "a::b",
            "my-helper::payload",
        ] {
            assert_eq!(
                dependency(&format!("git = \"{address}\", commit = \"{id}\"")),
                wrong
            );
        }
        let local = format!("git = \"https://[::1]/json.git\", commit = \"{id}\"");
        assert!(dependency(&local).is_ok());
    }

    // [PKG-13]
    #[test]
    fn a_dependency_from_git_can_ask_for_a_version() {
        let dependency = |text: &str| {
            let git = "git = \"https://example.com/json.git\"";
            let text =
                format!("[package]\nname = \"shop\"\n[dependencies]\njson = {{ {git}, {text} }}\n");
            parse(&text).map(|file| file.dependencies)
        };
        let version = |folder: Option<&str>| {
            Ok(vec![Dependency {
                name: "json".to_owned(),
                source: Source::Version(Versioned {
                    url: "https://example.com/json.git".to_owned(),
                    folder: folder.map(str::to_owned),
                    version: Requirement::parse("2.1").unwrap(),
                }),
            }])
        };
        assert_eq!(dependency("version = \"2.1\""), version(None));
        assert_eq!(dependency("version = \"2.1\", path = \".\""), version(None));
        assert_eq!(
            dependency("version = \"2.1\", path = \"./packages/json/\""),
            version(Some("packages/json"))
        );
        assert_eq!(
            dependency("version = \"^2.1\""),
            Err(ManifestError::Asked {
                name: "json".to_owned(),
                version: "^2.1".to_owned(),
            })
        );
        let both = format!("version = \"2.1\", commit = \"{}\"", "4f2a9c0d".repeat(5));
        assert_eq!(
            dependency(&both),
            Err(ManifestError::Commit("json".to_owned()))
        );
        assert_eq!(
            parse("[package]\nname = \"a\"\n[dependencies]\nb = { version = \"2.1\" }\n"),
            Err(ManifestError::NoPath("b".to_owned()))
        );
    }

    // [PKG-13]
    #[test]
    fn a_git_dependency_path_stays_in_the_repository() {
        let id = "4f2a9c0d".repeat(5);
        let git = "git = \"https://example.com/json.git\"";
        for path in [
            "../outside",
            "../../outside",
            "/abs/dir",
            "packages/../../outside",
        ] {
            let text = format!(
                "[package]\nname = \"shop\"\n[dependencies]\njson = {{ {git}, commit = \"{id}\", path = \"{path}\" }}\n"
            );
            assert_eq!(
                parse(&text),
                Err(ManifestError::GitPath("json".to_owned())),
                "{path}"
            );
        }
    }

    // [PKG-11]
    #[test]
    fn the_packages_that_may_contain_foreign_code() {
        let package = "[package]\nname = \"shop\"\n[trust]\n";
        let trusted = |text: &str| parse(&format!("{package}{text}")).map(|file| file.trusted);
        assert_eq!(
            trusted("foreign = [\"ui\", \"postgres\"]\n"),
            Ok(vec!["ui".to_owned(), "postgres".to_owned()])
        );
        assert_eq!(trusted(""), Ok(Vec::new()));
        assert_eq!(
            trusted("foreign = \"ui\"\n"),
            Err(ManifestError::Value("foreign".to_owned()))
        );
        assert_eq!(
            trusted("foreign = [1]\n"),
            Err(ManifestError::Value("foreign".to_owned()))
        );
        assert_eq!(
            trusted("everything = true\n"),
            Err(ManifestError::UnknownKey("everything".to_owned()))
        );
    }

    // [PKG-02]
    #[test]
    fn names_follow_the_rules_for_modules() {
        let named = |name: &str| parse(&format!("[package]\nname = \"{name}\"\n"));
        assert!(named("shop_api2").is_ok());
        assert!(named("_private").is_ok());
        for name in [
            "Shop", "shop-api", "2shop", "", "std", "a/b", "_", "fn", "match",
        ] {
            assert_eq!(named(name), Err(ManifestError::Name(name.to_owned())));
        }
    }
}
