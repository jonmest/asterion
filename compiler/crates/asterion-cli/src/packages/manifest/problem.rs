//! What can be wrong in an `asterion.toml`, and where.

use std::fmt::{self, Display, Formatter};
use std::ops::Range;

use asterion_spec::SpecRule;
use asterion_spec::library::SYSTEM_EFFECTS;

use crate::packages::manifest::mistake::{At, Mistake};
use crate::packages::manifest::read::{self, FILE};
use crate::packages::search::targets;
use crate::packages::version::{self, Requirement};

/// Why an `asterion.toml` cannot be used.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ManifestError {
    /// It is not TOML.
    Syntax {
        /// What is wrong, as a sentence.
        problem: String,
        /// Where it is, in bytes.
        at: Range<usize>,
    },
    /// A key that no rule describes, with the keys of the tables around it, such as `trust.name`.
    UnknownKey(String),
    /// The same, with a value that says where a dependency comes from.
    DependencyElsewhere(String),
    /// An `asterion` that is not one to three numbers (PKG-33).
    Compiler(String),
    /// The package is for other versions of `asterion` than this one (PKG-33).
    OtherCompiler(Requirement),
    /// A name in `targets` that is no target, or no name at all (PKG-03).
    Target(String),
    /// `browser_modules` in a package that is not for both targets (PKG-03).
    BrowserModules,
    /// The file of a workspace, where the file of a package is needed (PKG-04), with the folders of
    /// its packages.
    Workspace(Vec<String>),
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
    /// A key whose value has the wrong type, with the keys of the tables around it.
    Value(String),
    /// A name in `allows` of a dependency that is no system effect (PKG-11).
    NoSystemEffect {
        /// The keys of the tables around the list, such as `dependencies.titles`.
        place: String,
        name: String,
    },
    /// A key of `[image]` with a wrong value (PKG-31).
    Image {
        key: &'static str,
        /// What the value has to be.
        needs: &'static str,
    },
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
            Self::Syntax { problem, .. } => write!(f, "this is not TOML: {problem}"),
            Self::UnknownKey(key) | Self::DependencyElsewhere(key) => unknown_key(f, key),
            Self::Compiler(version) => no_asterion(f, version),
            Self::OtherCompiler(needed) => other_asterion(f, needed),
            Self::Target(name) => targets::not_a_target(f, name),
            Self::BrowserModules => targets::browser_modules(f),
            Self::Workspace(packages) => workspace(f, packages),
            Self::NoName => write!(
                f,
                "this package has no name: write `name = \"...\"` under `[package]`"
            ),
            Self::Name(name) => write!(
                f,
                "`{name}` cannot be the name of a package: write a small letter or `_`, and after \
                 it only letters, digits, and `_`, but not a word of the language, `_`, or `std`"
            ),
            Self::Number(version) => write!(
                f,
                "`{version}` cannot be the version of a package: a version is three numbers, \
                 such as `1.4.0`, and optionally a tag, such as `1.4.0-beta.1`"
            ),
            Self::Asked { name, version } => not_a_version(f, name, version),
            Self::Version(name) => write!(
                f,
                "a version needs the repository that has it: write `{name} = {{ git = \"...\", \
                 version = \"...\" }}`"
            ),
            Self::NoPath(name) => no_path(f, name),
            Self::Commit(name) => no_commit(f, name),
            Self::GitPath(name) => write!(
                f,
                "the dependency `{name}` needs `path` to be a relative path inside the repository, \
                 without `..`"
            ),
            Self::Twice(name) => write!(
                f,
                "`{name}` is in `[dependencies]` and in `[dev_dependencies]`: remove one of them"
            ),
            Self::Value(key) => {
                let name = key.rsplit_once('.').map_or(&**key, |(_, name)| name);
                write!(f, "`{name}` needs {}", needed(key))
            }
            Self::NoSystemEffect { name, .. } => {
                write!(
                    f,
                    "`{name}` is not a system effect, so remove it from `allows`"
                )
            }
            Self::Image { key, needs } => write!(f, "`{key}` of `[image]` needs {needs}"),
            Self::UnknownLayer { layer, uses } => unknown_layer(f, layer, uses),
            Self::NotDependency { layer, package } => not_dependency(f, layer, package),
            Self::OverlappingModules { .. } => overlap(f, self),
        }
    }
}

/// Writes the error about a key that no rule describes, after the names of the tables around it.
fn unknown_key(f: &mut Formatter<'_>, key: &str) -> fmt::Result {
    match key.rsplit_once('.') {
        Some((table, key)) => write!(f, "`{key}` is not a key of `[{table}]`"),
        None => write!(f, "`{key}` is not a key of `{FILE}`"),
    }
}

/// Writes the error about an `asterion` that is no version.
fn no_asterion(f: &mut Formatter<'_>, version: &str) -> fmt::Result {
    write!(
        f,
        "`{version}` is no version of Asterion: write one to three numbers, such as `{}`, which \
         means this version or a later one that is compatible with it",
        version::of_asterion().finished().shortest()
    )
}

/// Writes the error about a package for another version of `asterion`.
fn other_asterion(f: &mut Formatter<'_>, needed: &Requirement) -> fmt::Result {
    write!(
        f,
        "this package is for Asterion {needed}, and this is {}: install that version, or change \
         `asterion` when the package works with this one",
        version::of_asterion()
    )
}

/// Writes the error about the file of a workspace with these packages.
fn workspace(f: &mut Formatter<'_>, packages: &[String]) -> fmt::Result {
    f.write_str("this file describes a workspace, not a package: name one of its packages")?;
    for (index, package) in packages.iter().enumerate() {
        let before = if index == 0 { ": " } else { ", " };
        write!(f, "{before}`{package}`")?;
    }
    Ok(())
}

/// Writes the error about a dependency that does not say where it comes from.
fn no_path(f: &mut Formatter<'_>, name: &str) -> fmt::Result {
    write!(
        f,
        "the dependency `{name}` needs `{{ path = \"...\" }}`, `{{ git = \"...\", version = \
         \"...\" }}`, or `{{ git = \"...\", commit = \"...\" }}`"
    )
}

/// Writes the error about a dependency from Git without an address, a version, or a commit.
fn no_commit(f: &mut Formatter<'_>, name: &str) -> fmt::Result {
    write!(
        f,
        "the dependency `{name}` needs the address of a repository after `git`, and either \
         `version` or `commit`. After `commit` comes the full ID of a commit: 40 or 64 of the \
         characters `0` to `9` and `a` to `f`"
    )
}

/// Writes the error about a version that a dependency cannot ask for.
fn not_a_version(f: &mut Formatter<'_>, name: &str, version: &str) -> fmt::Result {
    write!(
        f,
        "the dependency `{name}` cannot ask for the version `{version}`: write one to \
                 three numbers, such as `2.1`, which means 2.1.0 or a later version that is \
                 compatible with it. Before 1.0.0, two numbers are needed, such as `0.4`"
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
            "the module `{module}` of the layer `{layer}` is inside `{other_module}`, which is \
             already in the layer `{other_layer}`: a module can only be in one layer"
        )
    }
}

/// What the value of `key` has to be, which has the names of the tables around it.
fn needed(key: &str) -> &'static str {
    let is_layer = key.starts_with("layers.");
    match key.rsplit_once('.') {
        None => "a table, which starts with a line such as `[package]`",
        Some(("layers", _)) => "a table, such as `{ modules = [\"domain\"], uses = [] }`",
        Some((_, "foreign")) if is_layer => "`true` or `false`",
        Some((_, read::ALLOWS)) => {
            "a list of system effects, such as `[\"Http\"]`, or `[]` for none"
        }
        Some((_, "folders" | "files" | "targets" | "browser_modules")) => LIST,
        Some((_, "modules" | "uses" | "packages")) if is_layer => LIST,
        Some(_) => "a text in quotes",
    }
}

/// Names between commas, each as code.
fn listed<'text>(names: impl Iterator<Item = &'text str>) -> String {
    let names: Vec<_> = names.map(|name| format!("`{name}`")).collect();
    names.join(", ")
}

const LIST: &str = "a list of texts, such as `[\"one\", \"two\"]`";

impl ManifestError {
    /// The error as a message with its place in the file.
    pub(crate) fn mistake(&self) -> Mistake {
        Mistake {
            rule: self.rule(),
            at: self.at(),
            message: self.to_string(),
            notes: self.note().into_iter().collect(),
        }
    }

    fn rule(&self) -> SpecRule {
        match self {
            Self::Name(_) => SpecRule::PKG_02,
            Self::Compiler(_) | Self::OtherCompiler(_) => SpecRule::PKG_33,
            Self::Target(_) | Self::BrowserModules => SpecRule::PKG_03,
            Self::Workspace(_) => SpecRule::PKG_04,
            Self::Version(_)
            | Self::Asked { .. }
            | Self::NoPath(_)
            | Self::Commit(_)
            | Self::GitPath(_) => SpecRule::PKG_13,
            Self::Twice(_) => SpecRule::PKG_18,
            Self::NoSystemEffect { .. } => SpecRule::PKG_11,
            Self::Image { .. } => SpecRule::PKG_31,
            Self::UnknownLayer { .. }
            | Self::NotDependency { .. }
            | Self::OverlappingModules { .. } => SpecRule::PKG_09,
            Self::Syntax { .. }
            | Self::UnknownKey(_)
            | Self::DependencyElsewhere(_)
            | Self::NoName
            | Self::Number(_)
            | Self::Value(_) => SpecRule::PKG_01,
        }
    }

    fn at(&self) -> At {
        let value = |keys: &[&str]| At::Value(keys.iter().map(ToString::to_string).collect());
        match self {
            Self::Syntax { at, .. } => At::Range(at.clone()),
            Self::UnknownKey(key) | Self::DependencyElsewhere(key) => {
                At::Key(key.split('.').map(str::to_owned).collect())
            }
            Self::Value(key) => At::Value(key.split('.').map(str::to_owned).collect()),
            Self::Compiler(_) | Self::OtherCompiler(_) => value(&["package", "asterion"]),
            Self::Target(_) => value(&["package", "targets"]),
            Self::BrowserModules => value(&["package", "browser_modules"]),
            Self::Workspace(_) => value(&["workspace"]),
            Self::NoName => value(&["package"]),
            Self::Number(_) => value(&["package", "version"]),
            Self::Name(name) => At::Named(name.clone()),
            Self::Version(name)
            | Self::NoPath(name)
            | Self::Commit(name)
            | Self::GitPath(name)
            | Self::Asked { name, .. } => At::Dependency(name.clone()),
            Self::Twice(name) => value(&["dev_dependencies", name]),
            Self::NoSystemEffect { place, name } => {
                let around = place.split('.').chain([read::ALLOWS, name]);
                At::Value(around.map(str::to_owned).collect())
            }
            Self::Image { key, .. } => value(&["image", key]),
            Self::UnknownLayer { layer, uses } => value(&["layers", layer, "uses", uses]),
            Self::NotDependency { layer, package } => {
                value(&["layers", layer, "packages", package])
            }
            Self::OverlappingModules { layer, module, .. } => {
                value(&["layers", layer, "modules", module])
            }
        }
    }

    /// What was meant by a name that does not exist.
    fn note(&self) -> Option<String> {
        if let Self::NoSystemEffect { name, .. } = self {
            let effects = SYSTEM_EFFECTS.iter().map(|effect| effect.name);
            let meant = asterion_compile::similar(name, effects.clone().map(str::to_owned));
            return Some(meant.map_or_else(
                || format!("the system effects are {}", listed(effects)),
                |meant| format!("did you mean `{meant}`?"),
            ));
        }
        if let Self::DependencyElsewhere(_) = self {
            return Some("write a dependency under `[dependencies]`".to_owned());
        }
        let Self::UnknownKey(key) = self else {
            return None;
        };
        let (table, key) = key.rsplit_once('.').unwrap_or(("", key));
        if table.is_empty() && read::known_keys("package").contains(&key) {
            return Some(format!("write `{key}` under `[package]`"));
        }
        let known = read::known_keys(table).iter().map(|key| (*key).to_owned());
        let meant = asterion_compile::similar(key, known)?;
        Some(format!("did you mean `{meant}`?"))
    }
}
