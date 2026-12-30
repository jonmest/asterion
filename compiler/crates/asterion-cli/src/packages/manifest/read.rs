//! What `asterion.toml` says about a package (PKG-01).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use asterion_compile::{Layer, PackageTargets};
use asterion_spec::library::SYSTEM_EFFECTS;
use toml::de::Error;

use crate::build::image::settings;
use crate::changes::proto;
use crate::packages::layers;
use crate::packages::manifest::problem::ManifestError;
use crate::packages::search::targets;
use crate::packages::version::{self, Requirement, Version};
use crate::packages::workspace;
use toml::{Table, Value};

/// The name of the file.
pub(crate) const FILE: &str = "asterion.toml";

/// The keys of the file of a package. A file with `workspace`, and `app` next to it, describes a
/// workspace (PKG-04), and has no other key.
const KEYS: [&str; 8] = [
    "package",
    "dependencies",
    "dev_dependencies",
    "layers",
    "image",
    "proto",
    "workspace",
    "app",
];

/// The key of a dependency with the system effects that it may use (PKG-11).
pub(crate) const ALLOWS: &str = "allows";

/// The keys of `[package]`. `license` and `description` are only for people (PKG-01).
const PACKAGE: [&str; 7] = [
    "name",
    "version",
    "asterion",
    "license",
    "description",
    "targets",
    "browser_modules",
];

/// The keys that the table with this name can have. A name such as `dependencies` alone has names of
/// packages.
pub(super) fn known_keys(table: &str) -> &'static [&'static str] {
    let around = table.split_once('.').map_or(table, |(around, _)| around);
    match around {
        "" => &KEYS,
        "package" => &PACKAGE,
        "dependencies" | "dev_dependencies" => &["path", "git", "version", "commit", ALLOWS],
        "layers" => &layers::KEYS,
        "image" => &settings::KEYS,
        "proto" => &proto::KEYS,
        _ => &[],
    }
}

/// The content of an `asterion.toml`.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Manifest {
    pub(crate) name: String,
    pub(crate) version: Option<Version>,
    /// The versions of `asterion` that the package is for (PKG-33).
    pub(crate) asterion: Option<Requirement>,
    pub(crate) dependencies: Vec<Dependency>,
    /// The dependencies that only test files may import (PKG-18).
    pub(crate) dev_dependencies: Vec<Dependency>,
    /// The layers of the package (PKG-09).
    pub(crate) layers: Vec<Layer>,
    /// What the package is compiled for, if the file says it (PKG-03).
    pub(crate) targets: Option<PackageTargets>,
}

impl Manifest {
    /// The system effects that each dependency may use, by its name (PKG-11).
    pub(crate) fn allowed(&self) -> BTreeMap<String, Vec<String>> {
        let lines = self.dependencies.iter().chain(&self.dev_dependencies);
        lines
            .map(|line| (line.name.clone(), line.allows.clone()))
            .collect()
    }
}

/// A line of `[dependencies]`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Dependency {
    pub(crate) name: String,
    pub(crate) source: Source,
    /// The system effects that it may use (PKG-11).
    pub(crate) allows: Vec<String>,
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

/// Reads the text of an `asterion.toml`.
pub(crate) fn parse(text: &str) -> Result<Manifest, ManifestError> {
    let table: Table = text.parse().map_err(|error: Error| ManifestError::Syntax {
        problem: error.message().to_owned(),
        at: error.span().unwrap_or_default(),
    })?;
    if table.contains_key("workspace") {
        let packages = workspace::named(&table).into_iter().map(str::to_owned);
        return Err(ManifestError::Workspace(packages.collect()));
    }
    let asterion = asterion(&table)?;
    // A newer version can have keys that this one does not know, which are no mistake.
    let other = asterion
        .clone()
        .filter(|asterion| !version::is_this(asterion));
    let read = package(&table, asterion);
    read.map_err(|error| other.map_or(error, ManifestError::OtherCompiler))
}

/// The versions of `asterion` that `[package]` names, if it does.
fn asterion(table: &Table) -> Result<Option<Requirement>, ManifestError> {
    let package = table.get("package").and_then(Value::as_table);
    let Some(text) = package.map_or(Ok(None), |package| text(package, "asterion"))? else {
        return Ok(None);
    };
    let asterion = Requirement::parse(text);
    let wrong = || ManifestError::Compiler(text.to_owned());
    asterion.ok_or_else(wrong).map(Some)
}

/// What the file of a package says, whose `asterion` was read before.
fn package(table: &Table, asterion: Option<Requirement>) -> Result<Manifest, ManifestError> {
    only_keys(table, "")?;
    let package = section(table, "package")?.ok_or(ManifestError::NoName)?;
    only_keys(package, "package")?;
    let version = text(package, "version")?.map(|text| {
        let wrong = || ManifestError::Number(text.to_owned());
        Version::parse(text).ok_or_else(wrong)
    });
    let version = version.transpose()?;
    let name = text(package, "name")?.ok_or(ManifestError::NoName)?;
    check_name(name)?;
    for for_people in ["license", "description"] {
        text(package, for_people)?;
    }
    let dependencies = listed(table, "dependencies")?;
    let dev_dependencies = listed(table, "dev_dependencies")?;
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
    let layers = layers::parse(table, &dependencies_of_package)?;
    // Only `asterion build --image` needs what it says, but every command shows its mistakes.
    settings::parse(table)?;
    proto::parse(table)?;
    Ok(Manifest {
        name: name.to_owned(),
        version,
        asterion,
        dependencies,
        dev_dependencies,
        layers,
        targets: targets::parse(package)?,
    })
}

/// The text of `key` in `[package]`, if it is there.
fn text<'table>(package: &'table Table, key: &str) -> Result<Option<&'table str>, ManifestError> {
    let Some(value) = package.get(key) else {
        return Ok(None);
    };
    let wrong = || ManifestError::Value(format!("package.{key}"));
    value.as_str().ok_or_else(wrong).map(Some)
}

/// The dependencies in the table `key`.
fn listed(table: &Table, key: &str) -> Result<Vec<Dependency>, ManifestError> {
    let mut dependencies = Vec::new();
    for (name, value) in section(table, key)?.into_iter().flatten() {
        check_name(name)?;
        let place = format!("{key}.{name}");
        dependencies.push(Dependency {
            name: name.clone(),
            source: source(&place, name, value)?,
            allows: allows(&place, value)?,
        });
    }
    Ok(dependencies)
}

/// The system effects that the dependency at `place` may use. Without `allows`, it may use none.
fn allows(place: &str, value: &Value) -> Result<Vec<String>, ManifestError> {
    let wrong = || ManifestError::Value(format!("{place}.{ALLOWS}"));
    let names = match value.get(ALLOWS) {
        Some(Value::Array(names)) => names,
        Some(_) => return Err(wrong()),
        None => return Ok(Vec::new()),
    };
    let names = names.iter().map(|name| match name {
        Value::String(name) if is_system_effect(name) => Ok(name.clone()),
        Value::String(name) => Err(ManifestError::NoSystemEffect {
            place: place.to_owned(),
            name: name.clone(),
        }),
        Value::Integer(_)
        | Value::Float(_)
        | Value::Boolean(_)
        | Value::Datetime(_)
        | Value::Array(_)
        | Value::Table(_) => Err(wrong()),
    });
    names.collect()
}

/// Whether the real handler of an effect with this name comes from the runtime (PRG-06).
fn is_system_effect(name: &str) -> bool {
    let mut effects = SYSTEM_EFFECTS.iter();
    effects.any(|effect| effect.name == name)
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

/// An error if `table`, which has this `name`, has a key that no rule describes.
pub(crate) fn only_keys(table: &Table, name: &str) -> Result<(), ManifestError> {
    let known = known_keys(name);
    let unknown = table.iter().find(|(key, _)| !known.contains(&key.as_str()));
    let Some((key, value)) = unknown else {
        return Ok(());
    };
    let full = if name.is_empty() {
        key.clone()
    } else {
        format!("{name}.{key}")
    };
    let is_dependency = ["", "package"].contains(&name)
        && value
            .as_table()
            .is_some_and(|value| value.contains_key("git") || value.contains_key("path"));
    Err(if is_dependency {
        ManifestError::DependencyElsewhere(full)
    } else {
        ManifestError::UnknownKey(full)
    })
}

/// Where the dependency `name` comes from, which the table `place` describes.
fn source(place: &str, name: &str, value: &Value) -> Result<Source, ManifestError> {
    let table = match value {
        Value::Table(table) => table,
        Value::String(_) => return Err(ManifestError::Version(name.to_owned())),
        Value::Integer(_)
        | Value::Float(_)
        | Value::Boolean(_)
        | Value::Datetime(_)
        | Value::Array(_) => return Err(ManifestError::NoPath(name.to_owned())),
    };
    only_keys(table, place)?;
    let text = |key: &str| match table.get(key) {
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(ManifestError::Value(format!("{place}.{key}"))),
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
            asterion: None,
            dependencies: vec![Dependency {
                name: "shop_api".to_owned(),
                source: Source::Path("../shop_api".to_owned()),
                allows: Vec::new(),
            }],
            dev_dependencies: Vec::new(),
            layers: Vec::new(),
            targets: None,
        };
        assert_eq!(parse(text), Ok(expected));
    }

    // [PKG-01]
    #[test]
    fn what_no_rule_describes_is_an_error() {
        let package = "[package]\nname = \"shop\"\n";
        let unknown = |lines: &str, key: &str| {
            let expected = Err(ManifestError::UnknownKey(key.to_owned()));
            assert_eq!(parse(&format!("{package}{lines}")), expected);
        };
        unknown("author = \"Ada\"\n", "package.author");
        unknown("[colors]\n", "colors");
        unknown(
            "[dependencies]\na = { pth = \"../a\" }\n",
            "dependencies.a.pth",
        );
        assert_eq!(
            parse(&format!("{package}[dependencies]\npostgres = \"2.1\"\n")),
            Err(ManifestError::Version("postgres".to_owned()))
        );
        assert_eq!(parse("[dependencies]\n"), Err(ManifestError::NoName));
        assert!(matches!(
            parse("[package\n"),
            Err(ManifestError::Syntax { .. })
        ));
    }

    // [PKG-01]
    #[test]
    fn a_license_and_a_description_are_text() {
        let package = "[package]\nname = \"shop\"\n";
        let both = format!("{package}license = \"MIT\"\ndescription = \"Orders\"\n");
        assert_eq!(parse(&both), parse(package));
        let wrong = Err(ManifestError::Value("package.license".to_owned()));
        assert_eq!(parse(&format!("{package}license = true\n")), wrong);
    }

    // [PKG-33]
    #[test]
    fn a_package_says_which_asterion_it_is_for() {
        let asterion = |text: &str| {
            let text = format!("[package]\nname = \"shop\"\nasterion = {text}\n");
            parse(&text).map(|file| file.asterion.map(|asterion| asterion.to_string()))
        };
        assert_eq!(asterion("\"0.1\""), Ok(Some("0.1".to_owned())));
        assert_eq!(asterion("\"7\""), Ok(Some("7".to_owned())));
        let wrong = ManifestError::Compiler(">=1".to_owned());
        assert_eq!(asterion("\">=1\""), Err(wrong));
        // Something that only the other version knows is no mistake.
        let other = ManifestError::OtherCompiler(Requirement::parse("7").unwrap());
        assert_eq!(asterion("\"7\"\nnewer = 1"), Err(other));
        let unknown = ManifestError::UnknownKey("package.newer".to_owned());
        assert_eq!(asterion("\"0.1\"\nnewer = 1"), Err(unknown));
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
            Err(ManifestError::Value("package.version".to_owned()))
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
                allows: Vec::new(),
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
                allows: Vec::new(),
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
    fn a_dependency_says_which_system_effects_it_may_use() {
        let allows = |text: &str| {
            let text = format!("[package]\nname = \"shop\"\n[dependencies]\nui = {{ {text} }}\n");
            parse(&text).map(|file| file.dependencies.into_iter().flat_map(|one| one.allows))
        };
        let allows = |text: &str| allows(text).map(Iterator::collect::<Vec<_>>);
        assert_eq!(
            allows("path = \"../ui\", allows = [\"IO\", \"Http\"]"),
            Ok(vec!["IO".to_owned(), "Http".to_owned()])
        );
        assert_eq!(allows("path = \"../ui\", allows = []"), Ok(Vec::new()));
        assert_eq!(allows("path = \"../ui\""), Ok(Vec::new()));
        for wrong in ["\"IO\"", "[1]", "true"] {
            let text = format!("path = \"../ui\", allows = {wrong}");
            let key = "dependencies.ui.allows".to_owned();
            assert_eq!(allows(&text), Err(ManifestError::Value(key)), "{wrong}");
        }
        // `Fail` and the effects that packages declare do nothing outside of the program.
        for name in ["Fail", "Test", "http", "Tasks"] {
            let wrong = ManifestError::NoSystemEffect {
                place: "dependencies.ui".to_owned(),
                name: name.to_owned(),
            };
            let text = format!("path = \"../ui\", allows = [\"{name}\"]");
            assert_eq!(allows(&text), Err(wrong));
        }
        // The list that named packages with foreign code is gone.
        let trust = "[package]\nname = \"shop\"\n[trust]\nforeign = [\"ui\"]\n";
        assert_eq!(
            parse(trust),
            Err(ManifestError::UnknownKey("trust".to_owned()))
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
