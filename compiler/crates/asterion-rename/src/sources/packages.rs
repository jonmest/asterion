//! Programs in files: packages with what they depend on, and single files with what they import.

use std::collections::BTreeSet;

use asterion_compile::{Dependency, Origin, Package, PackageTarget, PackageTargets, Source, Used};

use crate::request::{Files, LIBRARY, Result};

/// The file that makes a folder a package.
const MANIFEST: &str = "asterion.toml";

/// Code that is compiled together.
pub(crate) struct Program {
    /// What messages call it.
    pub(crate) name: String,
    pub(crate) packages: Vec<Package>,
}

/// The programs of a repository. A file that is in no package is a program with what it imports.
pub(crate) fn programs(files: &Files) -> Result<Vec<Program>> {
    let mut programs = Vec::new();
    let manifests = files.keys().map(|path| split(path));
    let manifests = manifests.filter(|(_, name)| *name == MANIFEST);
    let packages: Vec<_> = manifests.map(|(folder, _)| folder).collect();
    for folder in &packages {
        programs.push(Program {
            name: (*folder).to_owned(),
            packages: read_packages(files, folder)?,
        });
    }
    for path in with_ending(files, "ast") {
        let is_inside = packages.iter().any(|folder| below(path, folder).is_some());
        // The library is changed as a whole, and not as a program.
        if is_inside || below(path, LIBRARY).is_some() {
            continue;
        }
        programs.push(Program {
            name: path.to_owned(),
            packages: vec![alone(files, path)],
        });
    }
    Ok(programs)
}

/// The paths of the files with an ending.
pub(crate) fn with_ending<'files>(
    files: &'files Files,
    ending: &'files str,
) -> impl Iterator<Item = &'files str> {
    let paths = files.keys().map(String::as_str);
    paths.filter(move |path| {
        path.rsplit_once('.')
            .is_some_and(|(_, last)| last == ending)
    })
}

/// The folder of a path, and its last part.
fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

/// The path of a file inside of a folder.
pub(crate) fn below<'path>(path: &'path str, folder: &str) -> Option<&'path str> {
    if folder.is_empty() {
        return Some(path);
    }
    path.strip_prefix(folder)?.strip_prefix('/')
}

/// The folder that `path` is from `folder`, as `examples/b` for `../b` from `examples/a`.
fn joined(folder: &str, path: &str) -> String {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// A package, and all that it depends on in other folders.
fn read_packages(files: &Files, folder: &str) -> Result<Vec<Package>> {
    let mut folders = vec![folder.to_owned()];
    let mut packages = Vec::new();
    while let Some(folder) = folders.get(packages.len()).cloned() {
        let manifest = files.get(&joined(&folder, MANIFEST));
        let manifest: toml::Table = manifest.map_or("", String::as_str).parse()?;
        // A package that others use and that names no target is for all of them.
        let targets: &[_] = match packages.len() {
            0 => &[PackageTarget::Native],
            _ => &PackageTarget::ALL,
        };
        let mut package = package(files, &folder, &manifest, targets);
        for (table, used) in [
            ("dependencies", Used::Everywhere),
            ("test-dependencies", Used::InTests),
        ] {
            let listed = manifest.get(table).and_then(toml::Value::as_table);
            for (name, listed) in listed.into_iter().flatten() {
                let Some(path) = listed.get("path").and_then(toml::Value::as_str) else {
                    continue;
                };
                let path = joined(&folder, path);
                let place = folders.iter().position(|known| *known == path);
                let place = place.unwrap_or_else(|| {
                    folders.push(path);
                    folders.len() - 1
                });
                package.dependencies.push(Dependency {
                    name: name.clone(),
                    package: place,
                    used,
                });
            }
        }
        packages.push(package);
    }
    Ok(packages)
}

/// A package, which is for `targets` if it does not say it.
fn package(
    files: &Files,
    folder: &str,
    manifest: &toml::Table,
    targets: &[PackageTarget],
) -> Package {
    let about = manifest.get("package").and_then(toml::Value::as_table);
    let name = about.and_then(|about| about.get("name")?.as_str());
    let words = |name: &str| {
        let list = about.and_then(|about| about.get(name)?.as_array());
        let words = list.into_iter().flatten().filter_map(toml::Value::as_str);
        words.collect::<Vec<_>>()
    };
    let named = words("targets").into_iter();
    let named: Vec<_> = named.filter_map(PackageTarget::named).collect();
    let targets = if named.is_empty() { targets } else { &named };
    let mut sources = Vec::new();
    for (inside, origin) in [("src", Origin::Source), ("tests", Origin::Tests)] {
        let inside = joined(folder, inside);
        for path in with_ending(files, "ast") {
            let Some(module) = below(path, &inside).map(|name| name.trim_end_matches(".ast"))
            else {
                continue;
            };
            let module = if origin == Origin::Tests {
                format!("tests/{module}")
            } else {
                module.to_owned()
            };
            sources.push(source(files, path, module, origin));
        }
    }
    let mut package = of_sources(sources, targets);
    package.name = name.map(str::to_owned);
    let modules = words("browser_modules").into_iter();
    package.targets.browser_modules = modules.map(str::to_owned).collect();
    package
}

fn source(files: &Files, path: &str, module: String, origin: Origin) -> Source {
    Source {
        path: path.to_owned(),
        module,
        text: files.get(path).cloned().unwrap_or_default(),
        origin,
    }
}

/// A file with the modules that it imports: beside it, in a folder around it, or in the folder
/// `shared` next to its own.
fn alone(files: &Files, path: &str) -> Package {
    let (folder, _) = split(path);
    let mut sources = Vec::new();
    let mut seen = BTreeSet::new();
    let mut left = vec![(path.to_owned(), "main".to_owned())];
    while let Some((path, module)) = left.pop() {
        let source = source(files, &path, module, Origin::Source);
        for name in imported(&source.text) {
            let folders = [folder, &joined(folder, ".."), &joined(folder, "../shared")];
            let endings = [".ast", "/lib.ast"];
            let mut places = folders.iter().flat_map(|folder| {
                endings.map(|ending| joined(folder, &format!("{name}{ending}")))
            });
            let found = places.find(|place| files.contains_key(place));
            if let Some(found) = found.filter(|_| seen.insert(name.clone())) {
                left.push((found, name));
            }
        }
        sources.push(source);
    }
    of_sources(sources, &[PackageTarget::Native])
}

/// The modules of the program itself that a text imports.
fn imported(text: &str) -> Vec<String> {
    let lines = text.lines().filter_map(|line| line.strip_prefix("import "));
    let paths = lines.filter_map(|line| line.split_whitespace().next());
    let own = paths.filter(|path| !path.starts_with("std/"));
    own.map(str::to_owned).collect()
}

/// A package of some files.
pub(crate) fn of_sources(sources: Vec<Source>, targets: &[PackageTarget]) -> Package {
    Package {
        targets: PackageTargets {
            targets: targets.to_vec(),
            browser_modules: Vec::new(),
        },
        sources,
        ..Package::default()
    }
}

#[cfg(test)]
mod tests {
    use super::programs;

    // [PKG-05]
    #[test]
    fn a_package_comes_with_those_that_it_depends_on() {
        let files = [
            (
                "a/one/asterion.toml",
                "[package]\nname = \"one\"\n[dependencies]\ntwo = { path = \"../two\" }\n",
            ),
            ("a/one/src/main.ast", "import two\n"),
            ("a/one/tests/main_test.ast", ""),
            (
                "a/two/asterion.toml",
                "[package]\nname = \"two\"\ntargets = [\"browser\"]\n",
            ),
            ("a/two/src/lib.ast", ""),
            ("b/alone.ast", "import helper\nimport std/a\n"),
            ("b/helper.ast", ""),
        ];
        let files = files.map(|(path, text)| (path.to_owned(), text.to_owned()));
        let found = programs(&files.into_iter().collect()).unwrap();
        let found: Vec<_> = found
            .iter()
            .map(|program| {
                let packages = program.packages.iter().map(|package| {
                    let modules = package.sources.iter().map(|source| source.module.as_str());
                    modules.collect::<Vec<_>>().join(" ")
                });
                format!(
                    "{}: {}",
                    program.name,
                    packages.collect::<Vec<_>>().join(", ")
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                "a/one: main tests/main_test, lib",
                "a/two: lib",
                "b/alone.ast: main helper",
                "b/helper.ast: main",
            ]
        );
    }
}
