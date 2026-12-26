//! What a package is compiled for (PKG-03).

use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};

use asterion_compile::{PackageTarget, PackageTargets};
use toml::{Table, Value};

use crate::build::app;
use crate::disk;
use crate::packages::manifest::{self, FILE, Manifest, ManifestError};
use crate::packages::workspace;

/// What a package is for, and whether `--target` can say something else.
#[derive(Debug, Clone)]
pub(crate) struct Targets {
    pub(crate) package: PackageTargets,
    pub(crate) said: Said,
}

/// Where the targets of a package come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Said {
    /// The package says them, or what it is does: a library, or the page of an app.
    ByPackage,
    /// Nothing does, so it is for `native` unless `--target` says otherwise.
    ByNobody,
}

/// What a package is compiled for: a program, or its tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    Program,
    Tests,
}

/// A target that a command was told to use, and that the package does not have.
#[derive(Debug)]
pub(crate) struct NotFor {
    path: PathBuf,
    target: PackageTarget,
    purpose: Purpose,
}

impl Display for NotFor {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let what = match self.purpose {
            Purpose::Program => "`main` of this package",
            Purpose::Tests => "this package",
        };
        let (has, needs) = match self.target {
            PackageTarget::Browser => ("native programs", "a page needs"),
            PackageTarget::Native => ("the browser", "a native program needs"),
        };
        write!(
            f,
            "{}: {what} is only for {has}, and {needs} `targets = [\"{}\"]` under `[package]` in \
             its `{FILE}`",
            self.path.display(),
            self.target.name()
        )
    }
}

/// The targets that the table `[package]` names, if it does.
pub(crate) fn parse(package: &Table) -> Result<Option<PackageTargets>, ManifestError> {
    let texts = |key: &'static str| -> Result<Option<Vec<String>>, ManifestError> {
        let wrong = || ManifestError::Value(format!("package.{key}"));
        match package.get(key) {
            None => Ok(None),
            Some(Value::Array(texts)) => {
                let texts = texts.iter().map(|text| text.as_str().map(str::to_owned));
                texts.collect::<Option<_>>().ok_or_else(wrong).map(Some)
            }
            Some(_) => Err(wrong()),
        }
    };
    let mut targets = Vec::new();
    let named = texts("targets")?;
    for name in named.iter().flatten() {
        let target = PackageTarget::named(name);
        targets.push(target.ok_or_else(|| ManifestError::Target(name.clone()))?);
    }
    if named.is_some() && targets.is_empty() {
        return Err(ManifestError::Target(String::new()));
    }
    let browser_modules = texts("browser_modules")?.unwrap_or_default();
    let is_for_both = PackageTarget::ALL.iter().all(|each| targets.contains(each));
    if !browser_modules.is_empty() && !is_for_both {
        return Err(ManifestError::BrowserModules);
    }
    Ok(named.map(|_| PackageTargets {
        targets,
        browser_modules,
    }))
}

/// What the package in `folder` is for, whose file says `manifest`.
pub(crate) fn of(manifest: Option<&Manifest>, folder: &Path) -> Targets {
    let only = |target, said| Targets {
        package: PackageTargets {
            targets: vec![target],
            browser_modules: Vec::new(),
        },
        said,
    };
    let Some(manifest) = manifest else {
        return only(PackageTarget::Native, Said::ByNobody);
    };
    if let Some(package) = &manifest.targets {
        return Targets {
            package: package.clone(),
            said: Said::ByPackage,
        };
    }
    if is_page_of_app(folder) {
        return only(PackageTarget::Browser, Said::ByPackage);
    }
    if disk::is_file(&folder.join("src/main.ast")) {
        return only(PackageTarget::Native, Said::ByNobody);
    }
    Targets {
        package: PackageTargets {
            targets: PackageTarget::ALL.to_vec(),
            browser_modules: Vec::new(),
        },
        said: Said::ByPackage,
    }
}

/// Whether `[app]` of the workspace around `folder` names it as the page (PKG-30).
fn is_page_of_app(folder: &Path) -> bool {
    let Ok(folder) = disk::full_path(folder) else {
        return false;
    };
    let app = workspace::lock_folder(&folder).map(|root| app::at(&root));
    matches!(app, Ok(Ok(Some(app))) if app.page == folder)
}

/// What the package at `path` is for. If its file cannot be read, the compilation says so later.
fn at(path: &Path) -> Targets {
    let text = disk::read(&path.join(FILE)).ok();
    let manifest = text.and_then(|text| manifest::parse(&String::from_utf8_lossy(&text)).ok());
    of(manifest.as_ref(), path)
}

/// The target that a command uses for the package at `path`: the one that it was told to use, or
/// `native` if the package has it.
pub(crate) fn chosen(
    path: &Path,
    asked: Option<PackageTarget>,
    purpose: Purpose,
) -> Result<PackageTarget, NotFor> {
    let Targets { package, said } = at(path);
    let has = match purpose {
        Purpose::Program => package.of_module("main"),
        Purpose::Tests => package.targets,
    };
    match asked {
        Some(target) if said == Said::ByPackage && !has.contains(&target) => Err(NotFor {
            path: path.to_owned(),
            target,
            purpose,
        }),
        Some(target) => Ok(target),
        None if has.contains(&PackageTarget::Native) => Ok(PackageTarget::Native),
        None => Ok(PackageTarget::Browser),
    }
}

/// Whether the package at `path` says what it is for, which it does not while its file cannot be read.
pub(crate) fn are_known(path: &Path) -> bool {
    let Ok(text) = disk::read(&path.join(FILE)) else {
        return true;
    };
    manifest::parse(&String::from_utf8_lossy(&text)).is_ok()
}

/// Why `asterion dev` cannot show the package at `path`: it is not for the browser.
pub(crate) fn not_a_page(path: &Path) -> Option<NotFor> {
    let Targets { package, .. } = at(path);
    let is_page = package.of_module("main").contains(&PackageTarget::Browser);
    (!is_page).then(|| NotFor {
        path: path.to_owned(),
        target: PackageTarget::Browser,
        purpose: Purpose::Program,
    })
}

impl Targets {
    /// The targets if a command was told to use `asked`.
    pub(crate) fn or_asked(self, asked: Option<PackageTarget>) -> PackageTargets {
        match asked {
            Some(target) if self.said == Said::ByNobody => PackageTargets {
                targets: vec![target],
                browser_modules: Vec::new(),
            },
            Some(_) | None => self.package,
        }
    }
}

/// Writes the error about `targets` with a value that it cannot have, which is empty if it is no text.
pub(crate) fn not_a_target(f: &mut Formatter<'_>, name: &str) -> fmt::Result {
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
pub(crate) fn browser_modules(f: &mut Formatter<'_>) -> fmt::Result {
    write!(
        f,
        "`browser_modules` is for a package that is for both targets: write `targets = \
         [\"native\", \"browser\"]` too, or leave it out"
    )
}

#[cfg(test)]
mod tests {
    use asterion_compile::PackageTarget::{Browser, Native};
    use asterion_compile::PackageTargets;

    use crate::packages::manifest::{ManifestError, parse};

    fn targets(lines: &str) -> Result<Option<PackageTargets>, ManifestError> {
        parse(&format!("[package]\nname = \"ui\"\n{lines}")).map(|manifest| manifest.targets)
    }

    // [PKG-03]
    #[test]
    fn a_package_says_what_it_is_for() {
        assert_eq!(targets(""), Ok(None));
        let only = |targets: &[_], browser_modules: &[&str]| {
            Ok(Some(PackageTargets {
                targets: targets.to_vec(),
                browser_modules: browser_modules.iter().map(ToString::to_string).collect(),
            }))
        };
        assert_eq!(targets("targets = [\"native\"]\n"), only(&[Native], &[]));
        assert_eq!(
            targets("targets = [\"native\", \"browser\"]\nbrowser_modules = [\"screen\"]\n"),
            only(&[Native, Browser], &["screen"])
        );
    }

    // [PKG-03]
    #[test]
    fn other_targets_are_errors() {
        let unknown = |name: &str| Err(ManifestError::Target(name.to_owned()));
        assert_eq!(targets("targets = [\"node\"]\n"), unknown("node"));
        assert_eq!(targets("targets = []\n"), unknown(""));
        let wrong = Err(ManifestError::Value("package.targets".to_owned()));
        assert_eq!(targets("targets = \"native\"\n"), wrong);
        let message = ManifestError::Target("node".to_owned()).to_string();
        assert!(message.starts_with("Node is not a target"), "{message}");
    }

    // [PKG-03]
    #[test]
    fn modules_for_the_browser_are_a_part_of_a_package_for_both() {
        let modules = "browser_modules = [\"screen\"]\n";
        assert_eq!(targets(modules), Err(ManifestError::BrowserModules));
        let native = format!("targets = [\"native\"]\n{modules}");
        assert_eq!(targets(&native), Err(ManifestError::BrowserModules));
    }
}
