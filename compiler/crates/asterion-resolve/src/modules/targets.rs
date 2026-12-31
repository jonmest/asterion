//! The targets of a package, and what they do not have (PKG-03).

use asterion_diag::{Location, Report};
use asterion_span::FileId;
use asterion_spec::{OnlyOn, SpecRule};

use crate::modules::item_tree::{Foreign, Item, ItemKind};
use crate::modules::layers;
use crate::modules::names::Program;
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
        prefixes.any(|prefix| layers::covers(prefix, module))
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
    /// What it is, as a message says it, such as `` `std/system/files` ``.
    what: String,
    /// The call that needs it, if the module does not name it itself.
    called: Option<String>,
    /// The targets that have it.
    has: Vec<PackageTarget>,
    /// The targets of the module that uses it.
    needed: Vec<PackageTarget>,
    /// Whether the package has the file `asterion.toml`.
    is_named: bool,
    /// The path of the module that uses it.
    module: String,
    /// The package that has it, if that is another one of the program.
    other: Option<OtherPackage>,
}

/// A package that works on fewer targets than the module that imports from it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OtherPackage {
    name: String,
    /// The modules that only the browser can have, if the one that is imported is none of them.
    for_browser: Option<Vec<String>>,
}

impl TargetDenial {
    /// What is wrong, in one sentence.
    fn message(&self) -> String {
        let Some(called) = &self.called else {
            return format!(
                "{} works only in {}, and this module is for {}",
                self.what,
                list(&self.has),
                list(&self.needed)
            );
        };
        let also = if self.needed.len() > 1 { " also" } else { "" };
        let place = match self.has.as_slice() {
            [PackageTarget::Browser] => "as a native program",
            _ => "for the browser",
        };
        format!(
            "this program is{also} built {place}, which has no {}, and `{called}` needs it",
            self.what
        )
    }

    /// The error about it.
    #[must_use]
    pub fn report(&self, place: Location) -> Report {
        let report = Report::new(SpecRule::PKG_03, place, self.message());
        let [only] = self.has.as_slice() else {
            return report;
        };
        if let Some(other) = &self.other {
            return match other.advice() {
                Some(advice) if *only == PackageTarget::Browser => report.note(advice),
                Some(_) | None => report,
            };
        }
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
        if let Some(called) = &self.called {
            let kind = match only {
                PackageTarget::Native => "a native program",
                PackageTarget::Browser => "a page",
            };
            return report
                .note(format!(
                    "if it is only {kind}, write `targets = [\"{target}\"]` under `[package]` in its \
                     `asterion.toml`"
                ))
                .note(format!(
                    "otherwise put a handler of {} around `{called}`",
                    self.what
                ));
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

/// The programs of some targets, as in `native programs and the browser`.
fn list(targets: &[PackageTarget]) -> String {
    let targets: Vec<_> = targets.iter().map(|target| target.programs()).collect();
    targets.join(" and ")
}

impl OtherPackage {
    /// The lines that let programs of every target import the module.
    fn advice(&self) -> Option<String> {
        let modules = self.for_browser.as_ref()?;
        let name = &self.name;
        let shown: Vec<_> = modules.iter().map(|module| format!("`{module}`")).collect();
        let why = match &shown[..] {
            [] => format!("nothing in `{name}` needs the browser"),
            [only] => format!("only {only} of `{name}` needs the browser"),
            all => format!("only {} of `{name}` need the browser", all.join(", ")),
        };
        let mut lines = "`targets = [\"native\", \"browser\"]`".to_owned();
        if !modules.is_empty() {
            let quoted: Vec<_> = modules
                .iter()
                .map(|module| format!("\"{module}\""))
                .collect();
            lines = format!("{lines} and `browser_modules = [{}]`", quoted.join(", "));
        }
        Some(format!(
            "{why}: write {lines} under `[package]` in the `asterion.toml` of `{name}`"
        ))
    }
}

/// Why the module in the file `from` cannot import `path`, the module in `file`, and what to write
/// if that module only is in a package that is for something else.
pub(crate) fn import_without_target(
    program: Program<'_>,
    from: FileId,
    path: &str,
    file: FileId,
) -> Option<TargetDenial> {
    let modules = program.modules;
    let mut denial = modules.import_without_target(from, path, file)?;
    let package = modules.package_of(file);
    if modules.is_in_library(file) || package == modules.package_of(from) {
        return Some(denial);
    }
    let mut for_browser: Vec<FileId> = Vec::new();
    // A module that imports one of them is one as well, so this goes on until none is added.
    loop {
        let files = modules.files_of(package);
        let more = files.filter(|(_, file)| !for_browser.contains(file));
        let more: Vec<_> = more
            .filter(|(_, file)| needs_browser(program, *file, &for_browser))
            .map(|(_, file)| file)
            .collect();
        if more.is_empty() {
            break;
        }
        for_browser.extend(more);
    }
    let names = modules.files_of(package);
    let names = names.filter(|(_, file)| for_browser.contains(file));
    denial.other = Some(OtherPackage {
        name: modules.names.get(&package).cloned().unwrap_or_default(),
        for_browser: (!for_browser.contains(&file)).then(|| names.map(|(name, _)| name).collect()),
    });
    Some(denial)
}

/// Whether a module uses something that only the browser has, or one of the modules `known`.
fn needs_browser(program: Program<'_>, file: FileId, known: &[FileId]) -> bool {
    let tree = (program.trees)(file);
    let is_javascript =
        |item: &Item| matches!(item.kind, ItemKind::ExternFunction(Foreign::JavaScript(_)));
    tree.items.iter().any(is_javascript)
        || tree.imports.iter().any(|import| {
            let target = program.modules.find_from(file, &import.path);
            only_on(&import.path, None) == [PackageTarget::Browser]
                || target.is_some_and(|target| known.contains(&target))
        })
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

    /// Why the module in `from` cannot use the effect `name` of the module in `file`. A module for both
    /// targets can use what one of them has, because whoever calls it says where the effect comes from.
    #[must_use]
    pub fn effect_without_target(
        &self,
        from: FileId,
        file: FileId,
        name: &str,
    ) -> Option<TargetDenial> {
        let denial = self.effect_not_everywhere(from, file, name)?;
        let is_nowhere = !denial
            .needed
            .iter()
            .any(|target| denial.has.contains(target));
        is_nowhere.then_some(denial)
    }

    /// The denial if a target of the module in `from` does not have the effect `name` of the module in `file`.
    fn effect_not_everywhere(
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

    /// Why `main` in the module `from` cannot call a function that uses the effect `name` of the module in `file`:
    /// the system has to handle it on every target.
    /// `called` is the function as the code writes it.
    #[must_use]
    pub fn call_without_target(
        &self,
        from: FileId,
        file: FileId,
        name: &str,
        called: &str,
    ) -> Option<TargetDenial> {
        let denial = self.effect_not_everywhere(from, file, name)?;
        Some(TargetDenial {
            called: Some(called.to_owned()),
            ..denial
        })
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
            called: None,
            has,
            needed,
            is_named: self.names.contains_key(&self.package_of(from)),
            module: self.module_path(from).unwrap_or_default().to_owned(),
            other: None,
        })
    }

    /// The targets whose programs can have the module in `file`. The standard library does not name its targets, but
    /// the table says them. `None` if the package of the module names none.
    #[must_use]
    pub fn targets_with(&self, file: FileId) -> Option<Vec<PackageTarget>> {
        if self.is_in_library(file) {
            return Some(only_on(self.module_path(file)?, None));
        }
        self.targets_of(file)
    }

    /// The targets of the module in `file`. `None` if its package names none.
    #[must_use]
    pub fn targets_of(&self, file: FileId) -> Option<Vec<PackageTarget>> {
        let targets = self.targets.get(&self.package_of(file))?;
        let of_module = targets.of_module(self.module_path(file)?);
        (!targets.targets.is_empty()).then_some(of_module)
    }
}

/// The targets that have a module of the standard library, or an effect of it. A module without a row in
/// the table is where the nearest one above it is.
fn only_on(module: &str, effect: Option<&str>) -> Vec<PackageTarget> {
    let target = if effect.is_none() {
        OnlyOn::target_of(module)
    } else {
        let mut rows = OnlyOn::ALL.iter();
        let row = rows.find(|row| row.module == module && row.effect == effect);
        row.map(|row| row.target)
    };
    match target.and_then(PackageTarget::named) {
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
            let is_everywhere = row.target == "everywhere" && row.effect.is_none();
            let target = PackageTarget::named(row.target);
            assert!(is_everywhere || target.is_some(), "{row:?}");
        }
    }
}
