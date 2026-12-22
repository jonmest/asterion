//! The targets of a package, and what they do not have (PKG-03).

use asterion_diag::{Location, Report};
use asterion_span::FileId;
use asterion_spec::{OnlyOn, SpecRule};

use crate::modules::layers::covers;
use crate::modules::packages::{Modules, PackageId};

/// What a package can be compiled for (PKG-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PackageTarget {
    /// Machine code, for services and commands.
    Native,
    /// JavaScript, for pages.
    Browser,
}

impl PackageTarget {
    /// All of them.
    pub const ALL: [Self; 2] = [Self::Native, Self::Browser];

    /// The word for it in `asterion.toml` and in the specification.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Browser => "browser",
        }
    }

    /// The target with this name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|target| target.name() == name)
    }

    /// What messages call the programs of this target.
    fn programs(self) -> &'static str {
        match self {
            Self::Native => "native programs",
            Self::Browser => "the browser",
        }
    }
}

/// The targets of a package. Without any, nothing is checked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageTargets {
    /// Each target that every module works on.
    pub targets: Vec<PackageTarget>,
    /// The modules that only the browser has, each with everything below it.
    pub browser_modules: Vec<String>,
}

impl PackageTargets {
    /// Whether the module at this path is one that `browser_modules` names.
    #[must_use]
    pub fn is_browser_module(&self, module: &str) -> bool {
        let mut prefixes = self.browser_modules.iter();
        prefixes.any(|prefix| covers(prefix, module))
    }

    /// The targets of the module at this path.
    #[must_use]
    pub fn of_module(&self, module: &str) -> Vec<PackageTarget> {
        let mut targets = self.targets.clone();
        if self.is_browser_module(module) {
            targets.retain(|target| *target == PackageTarget::Browser);
        }
        targets
    }
}

/// Something that a module uses and that one of its targets does not have (PKG-03).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetDenial {
    /// What it is, as a message says it, such as `` `std/files` ``.
    what: String,
    /// The targets that have it.
    has: Vec<PackageTarget>,
    /// The targets of the module that uses it.
    needed: Vec<PackageTarget>,
    /// Whether the package has the file `asterion.toml`.
    is_named: bool,
    /// The path of the module that uses it.
    module: String,
}

impl TargetDenial {
    /// The error about it.
    #[must_use]
    pub fn report(&self, place: Location) -> Report {
        let list = |targets: &[PackageTarget]| {
            let targets: Vec<_> = targets.iter().map(|target| target.programs()).collect();
            targets.join(" and ")
        };
        let message = format!(
            "{} works only in {}, and this module is for {}",
            self.what,
            list(&self.has),
            list(&self.needed)
        );
        let report = Report::new(SpecRule::PKG_03, place, message);
        let [only] = self.has.as_slice() else {
            return report;
        };
        let target = only.name();
        if !self.is_named {
            return report.note(match only {
                PackageTarget::Native => {
                    "leave out `--target browser` to run it as a native program".to_owned()
                }
                PackageTarget::Browser => "code without an `asterion.toml` is for native programs \
                                           unless `--target browser` is there"
                    .to_owned(),
            });
        }
        let report = report.note(format!(
            "if this package is only for {}, write `targets = [\"{target}\"]` under `[package]` in \
             its `asterion.toml`",
            only.programs()
        ));
        let is_part = self.needed.len() > 1 && *only == PackageTarget::Browser;
        if !is_part {
            return report;
        }
        report.note(format!(
            "if only this module is for the browser, add \"{}\" to `browser_modules` there",
            self.module
        ))
    }
}

impl Modules {
    /// Gives a package its targets (PKG-03).
    pub fn set_targets(&mut self, package: PackageId, targets: PackageTargets) {
        self.targets.insert(package, targets);
    }

    /// Why the module in `from` cannot import `path`, the module in `file`: one of its targets
    /// does not have it.
    #[must_use]
    pub fn import_without_target(
        &self,
        from: FileId,
        path: &str,
        file: FileId,
    ) -> Option<TargetDenial> {
        if self.is_in_library(file) {
            return self.without_target(from, format!("`{path}`"), only_on(path, None));
        }
        let has = self.targets_of(file)?;
        self.without_target(from, format!("`{path}`"), has)
    }

    /// Why the module in `from` cannot use the effect `name` of the module in `file`.
    #[must_use]
    pub fn effect_without_target(
        &self,
        from: FileId,
        file: FileId,
        name: &str,
    ) -> Option<TargetDenial> {
        let module = self
            .module_path(file)
            .filter(|_| self.is_in_library(file))?;
        self.without_target(from, format!("`{name}`"), only_on(module, Some(name)))
    }

    /// Why the module in `file` cannot declare functions of JavaScript.
    #[must_use]
    pub fn javascript_without_target(&self, file: FileId) -> Option<TargetDenial> {
        let what = "a function of JavaScript".to_owned();
        self.without_target(file, what, vec![PackageTarget::Browser])
    }

    /// The denial if a target of the module in `from` is not in `has`.
    fn without_target(
        &self,
        from: FileId,
        what: String,
        has: Vec<PackageTarget>,
    ) -> Option<TargetDenial> {
        let needed = self.targets_of(from)?;
        if needed.iter().all(|target| has.contains(target)) {
            return None;
        }
        Some(TargetDenial {
            what,
            has,
            needed,
            is_named: self.names.contains_key(&self.package_of(from)),
            module: self.module_path(from).unwrap_or_default().to_owned(),
        })
    }

    /// The targets of the module in `file`. `None` if its package names none.
    #[must_use]
    pub fn targets_of(&self, file: FileId) -> Option<Vec<PackageTarget>> {
        let targets = self.targets.get(&self.package_of(file))?;
        let of_module = targets.of_module(self.module_path(file)?);
        (!targets.targets.is_empty()).then_some(of_module)
    }
}

/// The targets that have a module of the standard library, or an effect of it.
fn only_on(module: &str, effect: Option<&str>) -> Vec<PackageTarget> {
    let mut rows = OnlyOn::ALL.iter();
    let row = rows.find(|row| row.module == module && row.effect == effect);
    match row.and_then(|row| PackageTarget::named(row.target)) {
        Some(target) => vec![target],
        None => PackageTarget::ALL.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use asterion_spec::OnlyOn;

    use super::PackageTarget;

    // [PKG-03]
    #[test]
    fn every_row_of_the_table_names_a_target() {
        assert!(!OnlyOn::ALL.is_empty());
        for row in OnlyOn::ALL {
            assert!(PackageTarget::named(row.target).is_some(), "{row:?}");
        }
    }
}
