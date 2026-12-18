//! What `asterion.toml` says about a package (PKG-01).

use std::fmt::{self, Display, Formatter};

use toml::de::Error;
use toml::{Table, Value};

/// The name of the file.
pub(crate) const FILE: &str = "asterion.toml";

/// Keys of rules that are not part of the language yet.
const LATER: [&str; 8] = [
    "version",
    "asterion",
    "targets",
    "dev_dependencies",
    "layers",
    "workspace",
    "git",
    "commit",
];

/// The content of an `asterion.toml`.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Manifest {
    pub(crate) name: String,
    pub(crate) dependencies: Vec<Dependency>,
    /// The packages under `[trust]` that may contain foreign code (PKG-11).
    pub(crate) trusted: Vec<String>,
}

/// A line of `[dependencies]`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Dependency {
    pub(crate) name: String,
    /// Where its folder is, from the folder of the file.
    pub(crate) path: String,
}

/// Why an `asterion.toml` cannot be used.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ManifestError {
    /// It is not TOML. The text says where and why.
    Syntax(String),
    /// A key of a rule that is not part of the language yet.
    NotYet(String),
    UnknownKey(String),
    NoName,
    /// A name that does not follow the rules for names of modules (PKG-02).
    Name(String),
    /// A dependency that is given by a version and not by a path.
    Version(String),
    /// A dependency that is neither.
    NoPath(String),
    /// A key whose value has the wrong type.
    Value(String),
}

impl Display for ManifestError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(problem) => write!(f, "{}", problem.trim_end()),
            Self::NotYet(key) => write!(f, "`{key}` is not supported yet"),
            Self::UnknownKey(key) => write!(f, "`{key}` is not a key of `{FILE}`"),
            Self::NoName => write!(
                f,
                "a package needs a name: `[package]` with `name = \"...\"`"
            ),
            Self::Name(name) => write!(
                f,
                "`{name}` cannot be the name of a package: a name starts with a small letter or \
                 `_`, and goes on with letters, digits, and `_`"
            ),
            Self::Version(name) => write!(
                f,
                "versions are not supported yet: write `{name} = {{ path = \"...\" }}`"
            ),
            Self::NoPath(name) => {
                write!(f, "the dependency `{name}` needs `{{ path = \"...\" }}`")
            }
            Self::Value(key) => write!(f, "`{key}` has a value of the wrong type"),
        }
    }
}

/// Reads the text of an `asterion.toml`.
pub(crate) fn parse(text: &str) -> Result<Manifest, ManifestError> {
    let table: Table = text
        .parse()
        .map_err(|error: Error| ManifestError::Syntax(error.to_string()))?;
    only_keys(&table, &["package", "dependencies", "trust"])?;
    let package = section(&table, "package")?.ok_or(ManifestError::NoName)?;
    only_keys(package, &["name"])?;
    let name = match package.get("name") {
        Some(Value::String(name)) => name.clone(),
        Some(_) => return Err(ManifestError::Value("name".to_owned())),
        None => return Err(ManifestError::NoName),
    };
    check_name(&name)?;
    let mut dependencies = Vec::new();
    let listed = section(&table, "dependencies")?;
    for (name, value) in listed.into_iter().flatten() {
        check_name(name)?;
        dependencies.push(Dependency {
            name: name.clone(),
            path: path(name, value)?,
        });
    }
    Ok(Manifest {
        name,
        dependencies,
        trusted: trusted(&table)?,
    })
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

/// The path of a dependency.
fn path(name: &str, value: &Value) -> Result<String, ManifestError> {
    let table = match value {
        Value::Table(table) => table,
        Value::String(_) => return Err(ManifestError::Version(name.to_owned())),
        Value::Integer(_)
        | Value::Float(_)
        | Value::Boolean(_)
        | Value::Datetime(_)
        | Value::Array(_) => return Err(ManifestError::NoPath(name.to_owned())),
    };
    only_keys(table, &["path"])?;
    match table.get("path") {
        Some(Value::String(path)) => Ok(path.clone()),
        Some(_) | None => Err(ManifestError::NoPath(name.to_owned())),
    }
}

/// Names of packages follow the rules for names of modules (PKG-02). `std` is the standard library.
fn check_name(name: &str) -> Result<(), ManifestError> {
    let mut characters = name.chars();
    let starts_well = characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first == '_');
    let goes_on_well = characters.all(|other| other.is_ascii_alphanumeric() || other == '_');
    if starts_well && goes_on_well && name != "std" {
        Ok(())
    } else {
        Err(ManifestError::Name(name.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::{Dependency, Manifest, ManifestError, parse};

    // [PKG-01]
    #[test]
    fn a_name_and_dependencies_by_path() {
        let text =
            "[package]\nname = \"shop\"\n\n[dependencies]\nshop_api = { path = \"../shop_api\" }\n";
        let expected = Manifest {
            name: "shop".to_owned(),
            dependencies: vec![Dependency {
                name: "shop_api".to_owned(),
                path: "../shop_api".to_owned(),
            }],
            trusted: Vec::new(),
        };
        assert_eq!(parse(text), Ok(expected));
    }

    // [PKG-01]
    #[test]
    fn what_is_not_part_of_the_language_yet_is_an_error() {
        let later = |key: &str| Err(ManifestError::NotYet(key.to_owned()));
        let package = "[package]\nname = \"shop\"\n";
        assert_eq!(
            parse(&format!("{package}version = \"1.4.0\"\n")),
            later("version")
        );
        assert_eq!(parse(&format!("{package}[layers]\n")), later("layers"));
        assert_eq!(
            parse(&format!("{package}[dependencies]\npostgres = \"2.1\"\n")),
            Err(ManifestError::Version("postgres".to_owned()))
        );
        assert_eq!(
            parse(&format!("{package}[dependencies]\na = {{ git = \"x\" }}\n")),
            later("git")
        );
        assert_eq!(
            parse(&format!("{package}[colors]\n")),
            Err(ManifestError::UnknownKey("colors".to_owned()))
        );
        assert_eq!(parse("[dependencies]\n"), Err(ManifestError::NoName));
        assert!(matches!(parse("[package\n"), Err(ManifestError::Syntax(_))));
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
        for name in ["Shop", "shop-api", "2shop", "", "std", "a/b"] {
            assert_eq!(named(name), Err(ManifestError::Name(name.to_owned())));
        }
    }
}
