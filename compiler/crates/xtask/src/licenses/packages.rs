//! Which packages are inside `asterion` and its start programs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::Result;
use crate::files::Repository;

/// The Cargo workspaces, with the package in each that becomes a program of a release.
const PROGRAMS: [(&str, &str); 2] = [
    ("compiler", "asterion-cli"),
    ("compiler/runtime", "asterion-runtime"),
];

/// What the programs of a release are built for.
const TARGETS: [&str; 2] = ["x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"];

/// A package that is not our own.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Package {
    pub(crate) name: String,
    pub(crate) version: String,
    /// The licenses that its author names, such as `MIT OR Apache-2.0`.
    pub(crate) license: String,
    pub(crate) folder: PathBuf,
}

/// All packages in the programs of a release, for every machine and every start program.
pub(crate) fn find(repository: &Repository) -> Result<BTreeSet<Package>> {
    let mut found = BTreeSet::new();
    for (workspace, program) in PROGRAMS {
        for target in TARGETS {
            let metadata = metadata(repository, workspace, target)?;
            found.extend(inside(&metadata, program)?);
        }
    }
    Ok(found)
}

fn metadata(repository: &Repository, workspace: &str, target: &str) -> Result<Value> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--locked"])
        .args(["--all-features", "--filter-platform", target])
        .current_dir(repository.path(workspace))
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// The packages that `program` is linked with. Those that only run while it is built, which are
/// build scripts and macros, are not inside of it. But a package that a build script takes the code
/// of a C library from is: by habit, its name ends with `-src`.
fn inside(metadata: &Value, program: &str) -> Result<BTreeSet<Package>> {
    let packages: BTreeMap<&str, &Value> = by_id(&metadata["packages"])?;
    let nodes = metadata.pointer("/resolve/nodes");
    let nodes = by_id(nodes.ok_or("nothing is resolved")?)?;
    let start = packages.iter().find(|(_, package)| {
        package["source"].is_null() && package["name"].as_str() == Some(program)
    });
    let (start, _) = start.ok_or_else(|| format!("there is no package {program}"))?;

    let mut seen = BTreeSet::new();
    let mut found = BTreeSet::new();
    let mut waiting = vec![*start];
    while let Some(id) = waiting.pop() {
        let package = packages.get(id).ok_or("a package is missing")?;
        if is_macro(package) || !seen.insert(id) {
            continue;
        }
        if !package["source"].is_null() {
            found.insert(read(package)?);
        }
        let node = nodes.get(id).ok_or("a package is not resolved")?;
        let dependencies = list(&node["deps"])?.iter();
        for dependency in dependencies {
            let to = dependency["pkg"].as_str().ok_or("a package has no ID")?;
            if is_of_kind(dependency, None) {
                waiting.push(to);
                continue;
            }
            // Only its C code is inside, and nothing that it needs to compile that.
            let code = packages.get(to).filter(|package| {
                let name = package["name"].as_str();
                name.is_some_and(is_source) && is_of_kind(dependency, Some("build"))
            });
            if let Some(code) = code {
                found.insert(read(code)?);
            }
        }
    }
    Ok(found)
}

fn by_id(values: &Value) -> Result<BTreeMap<&str, &Value>> {
    let values = list(values)?.iter();
    Ok(values
        .filter_map(|value| Some((value["id"].as_str()?, value)))
        .collect())
}

fn list(value: &Value) -> Result<&Vec<Value>> {
    value.as_array().ok_or_else(|| "a list is missing".into())
}

fn is_macro(package: &Value) -> bool {
    let targets = package["targets"].as_array().into_iter().flatten();
    let mut kinds = targets.filter_map(|target| target["kind"].as_array());
    kinds.any(|kinds| kinds.iter().any(|kind| kind == "proc-macro"))
}

/// Whether the package with this name is the code of a C library.
pub(crate) fn is_source(name: &str) -> bool {
    name.ends_with("-src")
}

/// Whether a dependency is of this kind: `build` or `dev`, or none for an ordinary one.
fn is_of_kind(dependency: &Value, wanted: Option<&str>) -> bool {
    let mut kinds = dependency["dep_kinds"].as_array().into_iter().flatten();
    kinds.any(|kind| kind["kind"].as_str() == wanted)
}

fn read(package: &Value) -> Result<Package> {
    let field = |name: &str| {
        let text = package[name].as_str().map(str::to_owned);
        text.ok_or_else(|| format!("{}: there is no `{name}`", package["id"]))
    };
    let manifest = field("manifest_path")?;
    let folder = Path::new(&manifest).parent();
    Ok(Package {
        name: field("name")?,
        version: field("version")?,
        license: field("license")?,
        folder: folder.ok_or("a manifest is in no folder")?.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::inside;

    #[test]
    fn only_what_is_linked_counts() {
        let package = |name: &str, kind: &str| {
            json!({
                "id": name, "name": name, "version": "1.0.0", "license": "MIT",
                "source": if name == "own" { json!(null) } else { json!("registry") },
                "manifest_path": format!("/{name}/Cargo.toml"), "targets": [{ "kind": [kind] }],
            })
        };
        let node = |name: &str, deps: &[(&str, Option<&str>)]| {
            let deps = deps.iter();
            let deps = deps.map(|(to, kind)| json!({ "pkg": to, "dep_kinds": [{ "kind": kind }] }));
            json!({ "id": name, "deps": deps.collect::<Vec<_>>() })
        };
        let metadata = json!({
            "packages": [
                package("own", "bin"), package("linked", "lib"), package("below", "lib"),
                package("macros", "proc-macro"), package("in-macros", "lib"),
                package("tests", "lib"), package("script", "lib"), package("c-src", "lib"),
            ],
            "resolve": { "nodes": [
                node("own", &[("linked", None), ("macros", None), ("tests", Some("dev"))]),
                node("linked", &[("below", None), ("script", Some("build"))]),
                node("below", &[("c-src", Some("build"))]), node("c-src", &[("script", None)]),
                node("macros", &[("in-macros", None)]),
                node("in-macros", &[]), node("tests", &[]), node("script", &[]),
            ]},
        });
        let found = inside(&metadata, "own").unwrap();
        let names: Vec<_> = found.iter().map(|package| package.name.as_str()).collect();
        assert_eq!(names, ["below", "c-src", "linked"]);
        assert!(inside(&metadata, "nothing").is_err());
    }
}
