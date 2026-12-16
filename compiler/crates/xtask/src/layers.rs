//! Checks that crates depend only on what `layers.toml` allows (GRD-06, WS-13).

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use serde_json::Value;

use crate::Result;
use crate::files::Repository;

const LAYERS: &str = "compiler/layers.toml";

/// A dependency between two packages, as `cargo metadata` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Edge {
    from: String,
    to: String,
    used_by: UsedBy,
}

/// Which code of a crate uses a dependency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UsedBy {
    Everything,
    OnlyTests,
}

/// What `layers.toml` allows.
struct Layers {
    /// Third-party crates for tests.
    tests: BTreeSet<String>,
    /// The allowed dependencies of each crate.
    crates: BTreeMap<String, BTreeSet<String>>,
}

/// Reports crates that are not listed, dependencies that are not allowed, and crates without the
/// lints of the workspace.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let layers = Layers::parse(&repository.read(LAYERS)?)?;
    let metadata = metadata(repository)?;
    let names = workspace_crates(&metadata)?;
    let mut problems = layers.violations(&names, &edges(&metadata)?);
    for name in names {
        let manifest = format!("compiler/crates/{name}/Cargo.toml");
        let table: toml::Table = repository.read(&manifest)?.parse()?;
        let inherits = table.get("lints").and_then(|lints| lints.get("workspace"));
        if inherits.and_then(toml::Value::as_bool) != Some(true) {
            problems.push(format!(
                "{manifest}: add `[lints] workspace = true` (WS-01)"
            ));
        }
    }
    Ok(problems)
}

/// The names of all third-party packages in the dependency tree.
pub(crate) fn third_party(repository: &Repository) -> Result<BTreeSet<String>> {
    let metadata = metadata(repository)?;
    let packages = list(&metadata, "packages")?.iter();
    packages
        .filter(|package| !package["source"].is_null())
        .map(|package| text(package, "name"))
        .collect()
}

impl Layers {
    fn parse(toml: &str) -> Result<Self> {
        let table: toml::Table = toml.parse()?;
        let mut crates = BTreeMap::new();
        let listed = table.get("crates").and_then(toml::Value::as_table);
        for (name, entry) in listed.ok_or("layers.toml has no crates")? {
            let mut allowed = names(entry.get("internal"))?;
            allowed.extend(names(entry.get("external"))?);
            crates.insert(name.clone(), allowed);
        }
        let tests = names(table.get("tests"))?;
        Ok(Self { tests, crates })
    }

    fn violations(&self, names: &[String], edges: &[Edge]) -> Vec<String> {
        let unlisted = names
            .iter()
            .filter(|name| !self.crates.contains_key(*name))
            .map(|name| format!("{LAYERS}: {name} is not listed"));
        let forbidden = edges
            .iter()
            .filter(|edge| !self.allows(edge))
            .map(|edge| format!("{LAYERS}: {} must not depend on {}", edge.from, edge.to));
        unlisted.chain(forbidden).collect()
    }

    fn allows(&self, edge: &Edge) -> bool {
        (self.crates.get(&edge.from)).is_some_and(|allowed| allowed.contains(&edge.to))
            || (edge.used_by == UsedBy::OnlyTests && self.tests.contains(&edge.to))
    }
}

fn names(list: Option<&toml::Value>) -> Result<BTreeSet<String>> {
    let list = list
        .and_then(toml::Value::as_array)
        .ok_or("layers.toml: missing list")?;
    list.iter()
        .map(|name| {
            Ok(name
                .as_str()
                .ok_or("layers.toml: names are strings")?
                .to_owned())
        })
        .collect()
}

fn metadata(repository: &Repository) -> Result<Value> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--locked"])
        .current_dir(repository.path("compiler"))
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// Packages without a source are our own.
fn own_packages(metadata: &Value) -> Result<impl Iterator<Item = &Value>> {
    let packages = list(metadata, "packages")?.iter();
    Ok(packages.filter(|package| package["source"].is_null()))
}

fn workspace_crates(metadata: &Value) -> Result<Vec<String>> {
    own_packages(metadata)?
        .map(|package| text(package, "name"))
        .collect()
}

fn edges(metadata: &Value) -> Result<Vec<Edge>> {
    let mut edges = Vec::new();
    for package in own_packages(metadata)? {
        for dependency in list(package, "dependencies")? {
            edges.push(Edge {
                from: text(package, "name")?,
                to: text(dependency, "name")?,
                used_by: if dependency["kind"] == "dev" {
                    UsedBy::OnlyTests
                } else {
                    UsedBy::Everything
                },
            });
        }
    }
    Ok(edges)
}

fn list<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>> {
    let list = value.get(key).and_then(Value::as_array);
    list.ok_or_else(|| format!("cargo metadata has no `{key}`").into())
}

fn text(value: &Value, key: &str) -> Result<String> {
    let text = value.get(key).and_then(Value::as_str);
    Ok(text
        .ok_or_else(|| format!("cargo metadata has no `{key}`"))?
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::{Edge, Layers, UsedBy};

    const LAYERS: &str = r#"
        tests = ["insta"]
        [crates.low]
        internal = []
        external = ["hash"]
        [crates.high]
        internal = ["low"]
        external = []
    "#;

    fn violations(from: &str, to: &str, used_by: UsedBy) -> usize {
        let edge = Edge {
            from: from.to_owned(),
            to: to.to_owned(),
            used_by,
        };
        Layers::parse(LAYERS)
            .unwrap()
            .violations(&[], &[edge])
            .len()
    }

    #[test]
    fn only_listed_dependencies_are_allowed() {
        assert_eq!(violations("high", "low", UsedBy::Everything), 0);
        assert_eq!(violations("low", "hash", UsedBy::Everything), 0);
        assert_eq!(violations("low", "high", UsedBy::Everything), 1);
        assert_eq!(violations("low", "high", UsedBy::OnlyTests), 1);
        assert_eq!(violations("high", "hash", UsedBy::Everything), 1);
    }

    #[test]
    fn test_crates_are_allowed_only_in_tests() {
        assert_eq!(violations("low", "insta", UsedBy::OnlyTests), 0);
        assert_eq!(violations("low", "insta", UsedBy::Everything), 1);
    }

    #[test]
    fn every_crate_is_listed() {
        let layers = Layers::parse(LAYERS).unwrap();
        let problems = layers.violations(&["low".to_owned(), "new".to_owned()], &[]);
        assert_eq!(problems, ["compiler/layers.toml: new is not listed"]);
    }
}
