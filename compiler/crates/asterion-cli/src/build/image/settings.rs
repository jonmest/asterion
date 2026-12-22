//! The table `[image]` of an `asterion.toml` (PKG-31).

use std::path::{Component, Path};

use toml::{Table, Value};

use crate::packages::manifest::ManifestError;

/// The keys of `[image]`.
const KEYS: [&str; 4] = ["name", "files", "ports", "environment"];

/// What a package says about its container image.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    /// The name of the image, if it is not the one of the package.
    pub(crate) name: Option<String>,
    /// Files and folders to take along, from the folder of the package.
    pub(crate) files: Vec<String>,
    /// The ports that the program listens at. Sorted.
    pub(crate) ports: Vec<u16>,
    /// The variables of the environment that the program reads.
    pub(crate) environment: Vec<Variable>,
}

/// A variable of the environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Variable {
    pub(crate) name: String,
    /// The value that the image has for it. Without one, whoever starts the image sets it.
    pub(crate) value: Option<String>,
}

/// Reads `[image]`, if the file has it.
pub(crate) fn parse(table: &Table) -> Result<Settings, ManifestError> {
    let table = match table.get("image") {
        None => return Ok(Settings::default()),
        Some(Value::Table(table)) => table,
        Some(_) => return Err(ManifestError::Value("image".to_owned())),
    };
    if let Some(key) = table.keys().find(|key| !KEYS.contains(&key.as_str())) {
        return Err(ManifestError::UnknownKey(format!("image.{key}")));
    }
    let name = match table.get("name") {
        None => None,
        Some(Value::String(name)) => Some(name.clone()),
        Some(_) => return Err(ManifestError::Value("image.name".to_owned())),
    };
    Ok(Settings {
        name,
        files: files(table)?,
        ports: ports(table)?,
        environment: environment(table)?,
    })
}

/// The values of the list `key`, each read by `read`. An error that says what it `needs` if the
/// value is no list, or if one of them cannot be read.
fn list<T>(
    table: &Table,
    key: &'static str,
    needs: &'static str,
    read: impl Fn(&Value) -> Option<T>,
) -> Result<Vec<T>, ManifestError> {
    let wrong = || ManifestError::Image { key, needs };
    match table.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(values)) => values
            .iter()
            .map(|value| read(value).ok_or_else(wrong))
            .collect(),
        Some(_) => Err(wrong()),
    }
}

fn files(table: &Table) -> Result<Vec<String>, ManifestError> {
    let needs = "a list of files and folders in the folder of the package, without `..`";
    list(table, "files", needs, |value| {
        let name = value.as_str()?;
        let mut parts = Path::new(name).components();
        let is_inside = parts.all(|part| matches!(part, Component::Normal(_)));
        (!name.is_empty() && is_inside).then(|| name.to_owned())
    })
}

fn ports(table: &Table) -> Result<Vec<u16>, ManifestError> {
    let needs = "a list of numbers from 1 to 65535";
    let mut ports = list(table, "ports", needs, |value| {
        let port = u16::try_from(value.as_integer()?).ok()?;
        (port != 0).then_some(port)
    })?;
    ports.sort_unstable();
    ports.dedup();
    Ok(ports)
}

/// Whether the text can be the name of a variable of the environment. Commands that people copy
/// contain it, so it has nothing that a shell reads in its own way.
pub(crate) fn is_variable(name: &str) -> bool {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || "_.-".contains(letter);
    !name.is_empty() && !name.starts_with('-') && name.chars().all(is_part)
}

fn environment(table: &Table) -> Result<Vec<Variable>, ManifestError> {
    let key = "environment";
    let needs = "a list of variables, each once: `\"NAME=value\"` for one that the image sets, and \
                 `\"NAME\"` for one that whoever starts it sets. A name has letters of English, \
                 digits, `_`, `.`, and `-`";
    let variables = list(table, key, needs, |value| {
        let text = value.as_str()?;
        let (name, value) = match text.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (text, None),
        };
        (is_variable(name) && !text.contains(char::is_control)).then(|| Variable {
            name: name.to_owned(),
            value,
        })
    })?;
    let mut names: Vec<_> = variables.iter().map(|variable| &variable.name).collect();
    names.sort_unstable();
    names.dedup();
    if names.len() == variables.len() {
        Ok(variables)
    } else {
        Err(ManifestError::Image { key, needs })
    }
}

#[cfg(test)]
mod tests {
    use toml::Table;

    use super::{Settings, Variable, parse};
    use crate::packages::manifest::ManifestError;

    fn read(text: &str) -> Result<Settings, ManifestError> {
        parse(&text.parse::<Table>().unwrap())
    }

    // [PKG-31]
    #[test]
    fn the_table_says_what_an_image_has() {
        assert_eq!(read(""), Ok(Settings::default()));
        let text = "[image]\nname = \"ghcr.io/acme/shop\"\nfiles = [\"templates\", \"a/b.txt\"]\n\
                    ports = [9090, 80, 80]\nenvironment = [\"A=b=c\", \"EMPTY=\", \"KEY\"]\n";
        let variable = |name: &str, value: Option<&str>| Variable {
            name: name.to_owned(),
            value: value.map(str::to_owned),
        };
        let expected = Settings {
            name: Some("ghcr.io/acme/shop".to_owned()),
            files: vec!["templates".to_owned(), "a/b.txt".to_owned()],
            ports: vec![80, 9090],
            environment: vec![
                variable("A", Some("b=c")),
                variable("EMPTY", Some("")),
                variable("KEY", None),
            ],
        };
        assert_eq!(read(text), Ok(expected));
    }

    // [PKG-31]
    #[test]
    fn a_wrong_value_is_named() {
        for (line, message) in [
            (
                "port = [80]",
                "`image.port` is not a key of `asterion.toml`",
            ),
            ("name = 1", "`image.name` has a value of the wrong type"),
            ("files = [\"../a\"]", "`files` of `[image]` needs"),
            ("files = [\"/etc/passwd\"]", "`files` of `[image]` needs"),
            ("files = [\"\"]", "`files` of `[image]` needs"),
            ("ports = [0]", "`ports` of `[image]` needs"),
            ("ports = [70000]", "`ports` of `[image]` needs"),
            ("ports = 80", "`ports` of `[image]` needs"),
            ("environment = [\"=a\"]", "`environment` of `[image]` needs"),
            (
                "environment = [\"KEY$(id)\"]",
                "`environment` of `[image]` needs",
            ),
            (
                "environment = [\"A\", \"A=1\"]",
                "`environment` of `[image]` needs",
            ),
        ] {
            let error = read(&format!("[image]\n{line}\n")).unwrap_err().to_string();
            assert!(error.contains(message), "{line}: {error}");
        }
    }
}
