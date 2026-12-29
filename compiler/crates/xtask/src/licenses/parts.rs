//! The list of what is inside a release, in the form that programs read which look for known problems:
//! `CycloneDX` 1.6, as JSON.

use std::io::Write;

use serde_json::{Map, Value, json};

use super::packages::{self, Package};
use super::text::{self, COPIED};
use crate::Result;
use crate::files::Repository;

/// A package or a library in the list.
type Part = Map<String, Value>;

/// Writes the list of the packages and libraries that are inside the programs of a release.
pub(crate) fn write_parts(repository: &Repository, out: &mut impl Write) -> Result<()> {
    let mut parts = Vec::new();
    for package in packages::find(repository)? {
        if let Some(library) = text::library_of(&package)? {
            parts.push(library_in(&package, library.name, library.license));
        }
        parts.push(of_cargo(&package));
    }
    for copied in COPIED {
        let (name, version) = copied.name.rsplit_once(' ').unwrap_or((copied.name, ""));
        parts.push(part(name, version, copied.license));
    }
    let list = json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": { "component": {
            "type": "application",
            "name": "asterion",
            "version": env!("CARGO_PKG_VERSION"),
            "licenses": [{ "expression": env!("CARGO_PKG_LICENSE") }],
        } },
        "components": parts,
    });
    serde_json::to_writer_pretty(&mut *out, &list)?;
    writeln!(out)?;
    Ok(())
}

fn of_cargo(package: &Package) -> Part {
    let Package { name, version, .. } = package;
    let mut made = part(name, version, &package.license.replace('/', " OR "));
    // In such an address, a `+` stands for a space.
    let version = version.replace('+', "%2B");
    let address = format!("pkg:cargo/{name}@{version}");
    made.insert("bom-ref".to_owned(), json!(address));
    made.insert("purl".to_owned(), json!(address));
    made
}

/// A C library that a package brings along. By habit, the version of the package has that of the library
/// after a `+`.
fn library_in(package: &Package, name: &str, license: &str) -> Part {
    let version = package.version.split_once('+').map(|(_, version)| version);
    let version = version.unwrap_or_default().trim_start_matches("zstd.");
    let mut made = part(name, version, license);
    let from = format!("in the package {} {}", package.name, package.version);
    made.insert("description".to_owned(), json!(from));
    made
}

fn part(name: &str, version: &str, license: &str) -> Part {
    // Words such as "public domain" are no expression of SPDX, which has to be one.
    let license = if license
        .split(' ')
        .any(|word| word == "and" || word == "domain")
    {
        json!({ "license": { "name": license } })
    } else {
        json!({ "expression": license.replace("  OR  ", " OR ") })
    };
    let mut made = Part::from_iter([
        ("type".to_owned(), json!("library")),
        ("name".to_owned(), json!(name)),
        ("licenses".to_owned(), json!([license])),
    ]);
    if !version.is_empty() {
        made.insert("version".to_owned(), json!(version));
    }
    made
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::write_parts;
    use crate::files::Repository;

    #[test]
    fn the_list_names_packages_and_the_libraries_in_them() {
        let mut out = Vec::new();
        write_parts(&Repository::find().unwrap(), &mut out).unwrap();
        let list: Value = serde_json::from_slice(&out).unwrap();
        let parts = list["components"].as_array().unwrap();
        let find = |name: &str| parts.iter().find(|part| part["name"] == name).unwrap();

        let ring = find("ring");
        assert_eq!(
            ring["licenses"],
            json!([{ "expression": "Apache-2.0 AND ISC" }])
        );
        assert!(
            ring["purl"]
                .as_str()
                .unwrap()
                .starts_with("pkg:cargo/ring@0.17")
        );
        assert_eq!(
            find("stringprep")["licenses"][0]["expression"],
            "MIT OR Apache-2.0"
        );
        assert_eq!(
            find("SQLite")["licenses"][0]["license"]["name"],
            "public domain"
        );
        assert!(
            find("OpenSSL")["version"]
                .as_str()
                .unwrap()
                .starts_with(char::is_numeric)
        );
        assert_eq!(find("musl")["version"], "1.2.5");
        assert!(!parts.iter().any(|part| part["name"] == "proptest"));
    }
}
