//! Checks that crates depend only on what `layers.toml` allows (GRD-06, WS-13).

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use serde_json::Value;

use crate::Result;
use crate::files::Repository;

const LAYERS: &str = "compiler/layers.toml";

/// The Cargo workspaces whose crates `layers.toml` lists. The runtime library is a workspace of
/// its own (decision 0029).
const WORKSPACES: [&str; 2] = ["compiler", "compiler/runtime"];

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
    /// Our own crates that a crate may use in its tests only.
    test_only: BTreeMap<String, BTreeSet<String>>,
}

/// An own package of a workspace.
#[derive(Debug, PartialEq, Eq)]
struct Package {
    name: String,
    /// The path of its `Cargo.toml` from the repository root.
    manifest: String,
}

/// Reports crates that are not listed, dependencies that are not allowed, crates without the
/// lints of the workspace, and crates without a README.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let layers = Layers::parse(&repository.read(LAYERS)?)?;
    let mut packages = BTreeMap::new();
    let mut edges = Vec::new();
    for workspace in WORKSPACES {
        let metadata = metadata(repository, workspace)?;
        for package in own_packages(repository, &metadata)? {
            packages.insert(package.name.clone(), package);
        }
        edges.extend(self::edges(&metadata)?);
    }
    edges.sort_by(|left, right| (&left.from, &left.to).cmp(&(&right.from, &right.to)));
    edges.dedup();
    let names: Vec<String> = packages.keys().cloned().collect();
    let mut problems = layers.violations(&names, &edges);
    for package in packages.values() {
        problems.extend(manifest_problems(repository, package)?);
    }
    Ok(problems)
}

/// Reports a crate without `[lints] workspace = true` (WS-01) or without a README (WS-15).
fn manifest_problems(repository: &Repository, package: &Package) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    let manifest = &package.manifest;
    let table: toml::Table = repository.read(manifest)?.parse()?;
    let inherits = table.get("lints").and_then(|lints| lints.get("workspace"));
    if inherits.and_then(toml::Value::as_bool) != Some(true) {
        problems.push(format!(
            "{manifest}: add `[lints] workspace = true` (WS-01)"
        ));
    }
    let folder = manifest.strip_suffix("/Cargo.toml").unwrap_or(manifest);
    match repository.read(&format!("{folder}/README.md")) {
        Ok(text) if !text.trim().is_empty() => {}
        Ok(_) | Err(_) => problems.push(format!("{folder}: add a README.md (WS-15)")),
    }
    Ok(problems)
}

/// The names of all third-party packages in the dependency tree of one workspace.
pub(crate) fn third_party(repository: &Repository, workspace: &str) -> Result<BTreeSet<String>> {
    let metadata = metadata(repository, workspace)?;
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
        let mut test_only = BTreeMap::new();
        let listed = table.get("crates").and_then(toml::Value::as_table);
        for (name, entry) in listed.ok_or("layers.toml has no crates")? {
            let mut allowed = names(entry.get("internal"))?;
            allowed.extend(names(entry.get("external"))?);
            crates.insert(name.clone(), allowed);
            if let Some(only) = entry.get("test-only") {
                test_only.insert(name.clone(), names(Some(only))?);
            }
        }
        let tests = names(table.get("tests"))?;
        Ok(Self {
            tests,
            crates,
            test_only,
        })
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
            || (edge.used_by == UsedBy::OnlyTests && self.allows_in_tests(edge))
    }
}

impl Layers {
    /// Third-party crates for tests, and our own crates that the entry lists as `test-only`.
    fn allows_in_tests(&self, edge: &Edge) -> bool {
        let own = self.test_only.get(&edge.from);
        self.tests.contains(&edge.to) || own.is_some_and(|only| only.contains(&edge.to))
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

fn metadata(repository: &Repository, workspace: &str) -> Result<Value> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--locked"])
        .current_dir(repository.path(workspace))
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// Packages without a source are our own.
fn own_package_values(metadata: &Value) -> Result<impl Iterator<Item = &Value>> {
    let packages = list(metadata, "packages")?.iter();
    Ok(packages.filter(|package| package["source"].is_null()))
}

/// The own packages of a workspace with the place of their manifests.
fn own_packages(repository: &Repository, metadata: &Value) -> Result<Vec<Package>> {
    let mut found = Vec::new();
    for package in own_package_values(metadata)? {
        found.push(Package {
            name: text(package, "name")?,
            manifest: repository.relative(&text(package, "manifest_path")?)?,
        });
    }
    Ok(found)
}

fn edges(metadata: &Value) -> Result<Vec<Edge>> {
    let mut edges = Vec::new();
    for package in own_package_values(metadata)? {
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
        test-only = ["helper"]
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
    fn own_test_crates_are_allowed_only_in_tests_of_their_crate() {
        assert_eq!(violations("high", "helper", UsedBy::OnlyTests), 0);
        assert_eq!(violations("high", "helper", UsedBy::Everything), 1);
        assert_eq!(violations("low", "helper", UsedBy::OnlyTests), 1);
    }

    #[test]
    fn every_crate_is_listed() {
        let layers = Layers::parse(LAYERS).unwrap();
        let problems = layers.violations(&["low".to_owned(), "new".to_owned()], &[]);
        assert_eq!(problems, ["compiler/layers.toml: new is not listed"]);
    }
}
