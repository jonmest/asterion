//! The names that a module declares and imports (section 3 of the modules chapter).

use asterion_diag::{Diagnostics, Edge, Edit, Fix, Location, Report};
use asterion_span::{FileId, ItemId, NodeId, Span, Symbol, TextRange, UnorderedMap};
use asterion_spec::SpecRule;

use crate::modules::elsewhere::{self, Missing};
use crate::modules::item_tree::{Foreign, Import, Item, ItemKind, ItemTree, Visibility};
use crate::modules::layers::LayerDenial;
use crate::modules::names::{Definition, Program};
use crate::modules::packages::OnlyForTests;
use crate::modules::suggest::Listing;
use crate::modules::{other_names, suggest, targets};

/// The names that a module declares and imports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleScope {
    definitions: UnorderedMap<Symbol, Definition>,
    /// The types that this module declares, by the names of their variants.
    owners: UnorderedMap<Symbol, Vec<ItemId>>,
    /// All names, in the order in which they were added.
    names: Vec<Symbol>,
}

impl ModuleScope {
    /// What `name` stands for in the module, apart from the prelude.
    #[must_use]
    pub fn find(&self, name: Symbol) -> Option<Definition> {
        self.definitions.get(&name).copied()
    }

    /// The types of this module that have a variant called `name`.
    pub(crate) fn owners(&self, name: Symbol) -> &[ItemId] {
        self.owners.get(&name).map_or(&[], Vec::as_slice)
    }

    /// All names that the module declares and imports, in the order in which they were added.
    #[must_use]
    pub fn names(&self) -> &[Symbol] {
        &self.names
    }
}

/// Finds the names that the module in `file` can use, and reports imports that do not work.
#[must_use]
pub fn module_scope(file: FileId, program: &Program<'_>) -> (ModuleScope, Diagnostics) {
    let mut builder = Builder {
        file,
        program: *program,
        scope: ModuleScope {
            definitions: UnorderedMap::default(),
            owners: UnorderedMap::default(),
            names: Vec::new(),
        },
        places: UnorderedMap::default(),
        diagnostics: Diagnostics::default(),
    };
    let tree = (program.trees)(file);
    builder.check_layers();
    for item in &tree.items {
        builder.declare(item);
    }
    for import in &tree.imports {
        builder.import(import, tree);
    }
    (builder.scope, builder.diagnostics)
}

struct Builder<'program> {
    file: FileId,
    program: Program<'program>,
    scope: ModuleScope,
    /// Where each name comes from.
    places: UnorderedMap<Symbol, Location>,
    diagnostics: Diagnostics,
}

impl Builder<'_> {
    fn check_layers(&mut self) {
        let modules = self.program.modules;
        if let Some(denial) = modules.unlayered(self.file) {
            let range = TextRange::default();
            let place = Location::Text(Span {
                file: self.file,
                range,
            });
            self.diagnostics.error(layer_denial(denial, place));
        }
    }

    fn declare(&mut self, item: &Item) {
        let place = Location::node(item.id, item.name);
        if let ItemKind::ExternFunction(foreign) = &item.kind {
            let modules = self.program.modules;
            if let Foreign::JavaScript(_) = foreign
                && let Some(denial) = modules.javascript_without_target(self.file)
            {
                self.diagnostics.error(denial.report(place).once());
            }
            if let Some(denial) = modules.forbidden_foreign(self.file) {
                self.diagnostics.error(layer_denial(denial, place));
            }
        }
        let name = item.id.name;
        if item.kind == ItemKind::Test {
            self.check_test_name(item, place);
        } else if item.has_own_name() && item.name != NodeId::ROOT {
            self.add(name, definition(item), place, SpecRule::MOD_29);
            self.add_variants(item);
        }
    }

    // [MOD-22]
    fn check_test_name(&mut self, item: &Item, place: Location) {
        if item.id.earlier_duplicates > 0 {
            let first = self.places.get(&item.id.name).copied();
            let mut report = Report::new(
                SpecRule::MOD_22,
                place,
                "another test in this file has the same name",
            );
            if let Some(first) = first {
                report = report.label(first, "the first one");
            }
            self.diagnostics.error(report);
        } else {
            self.places.insert(item.id.name, place);
        }
    }

    fn add(&mut self, name: Symbol, definition: Definition, place: Location, rule: SpecRule) {
        let known = self.scope.definitions.get(&name).copied();
        if let Some(Definition::Error(_)) = known {
            // The first import failed, which was reported.
            self.places.insert(name, place);
            self.scope.definitions.insert(name, definition);
            return;
        }
        if let (Some(_), Definition::Error(_)) = (known, definition) {
            return;
        }
        if let Some(first) = self.places.get(&name).copied() {
            let text = self.program.text(name);
            let mut report = Report::new(
                rule,
                place,
                format!("this module already has something called `{text}`"),
            )
            .label(first, "the first one");
            if matches!(definition, Definition::Module(_)) {
                report = report.note(format!(
                    "give the module another name here: `import ... as my_{text}`"
                ));
            }
            if let (Some(Definition::Module(file)), Definition::Function(function)) =
                (known, definition)
                && function.file == file
            {
                // [EXP-29]
                report = report.note(format!(
                    "leave `{text}` out after `with`: the import of the module is enough for the \
                     tag `{text}\"...\"`, and `{text}.{text}` is the function"
                ));
            }
            self.diagnostics.error(report);
            return;
        }
        self.places.insert(name, place);
        self.scope.definitions.insert(name, definition);
        self.scope.names.push(name);
    }

    fn add_variants(&mut self, item: &Item) {
        for name in item.variants(self.file) {
            let mut owners = self.scope.owners.get(name).cloned().unwrap_or_default();
            owners.push(item.id);
            self.scope.owners.insert(*name, owners);
        }
    }

    fn import(&mut self, import: &Import, tree: &ItemTree) {
        let at = |node| Location::node(tree.imports_id, node);
        // Without a name, the parser has already reported an error.
        let Some(binding) = import.binding else {
            return;
        };
        let modules = self.program.modules;
        let module = modules.find_from(self.file, &import.path);
        let only_for_tests = module.and_then(|_| modules.only_for_tests(self.file, &import.path));
        if let Some(why) = only_for_tests {
            let report = for_tests(why, &import.path, at(import.node));
            self.error_import(import, binding, report, tree);
            return;
        }
        let denied = module.and_then(|_| modules.forbidden_import(self.file, &import.path));
        if let Some(denial) = denied {
            let report = layer_denial(denial, at(import.node));
            self.error_import(import, binding, report, tree);
            return;
        }
        let without = module.and_then(|file| {
            let denial =
                targets::import_without_target(self.program, self.file, &import.path, file)?;
            Some(denial.report(at(import.node)))
        });
        if let Some(report) = without {
            self.error_import(import, binding, report, tree);
            return;
        }
        let Some(file) = module else {
            let report = self.unknown_module(import, at(import.node));
            self.error_import(import, binding, report, tree);
            return;
        };
        self.add_imported(import, binding, file, tree);
    }

    /// Adds the names of an import of the module in `file`.
    fn add_imported(&mut self, import: &Import, binding: Symbol, file: FileId, tree: &ItemTree) {
        let at = |node| Location::node(tree.imports_id, node);
        let same = tree
            .imports
            .iter()
            .filter(|other| other.is_same_module(import));
        let same: Vec<&Import> = same.collect();
        let is_first = same.first().is_none_or(|first| first.node == import.node);
        if is_first {
            let module = Definition::Module(file);
            self.add(binding, module, at(import.node), SpecRule::MOD_08);
        } else if let [first, second, ..] = same[..]
            && second.node == import.node
        {
            let report = elsewhere::imported_twice(&self.program, &same, at(import.node));
            self.diagnostics
                .error(report.label(at(first.node), "the first one"));
        }
        for imported in &import.names {
            let earlier = same.iter().take_while(|other| other.node != import.node);
            let mut earlier = earlier.flat_map(|other| &other.names);
            if earlier.any(|other| other.name == imported.name) {
                continue;
            }
            let place = at(imported.node);
            let module = Module {
                path: &import.path,
                file,
            };
            let definition = match self.importable(module, imported.name, place) {
                Ok(item) => definition(&item),
                Err(report) => Definition::Error(self.diagnostics.error(*report)),
            };
            self.add(imported.name, definition, place, SpecRule::MOD_08);
        }
    }

    fn error_import(&mut self, import: &Import, binding: Symbol, report: Report, tree: &ItemTree) {
        let at = |node| Location::node(tree.imports_id, node);
        let definition = Definition::Error(self.diagnostics.error(report));
        self.add(binding, definition, at(import.node), SpecRule::MOD_08);
        for imported in &import.names {
            self.add(
                imported.name,
                definition,
                at(imported.node),
                SpecRule::MOD_08,
            );
        }
    }

    fn unknown_module(&self, import: &Import, place: Location) -> Report {
        let path = &import.path;
        let report = Report::new(
            SpecRule::MOD_08,
            place,
            format!("there is no module `{path}`"),
        );
        let modules = self.program.modules;
        let first = path.split_once('/').map_or(&**path, |(first, _)| first);
        if modules.is_other_package(self.file, first) {
            let message = format!("this package does not depend on `{first}`");
            let report = Report::new(SpecRule::PKG_06, place, message);
            return report.note(match modules.offer_for(self.file, first) {
                Some(entry) => format!("add the line `{entry}` under `[dependencies]` in the `asterion.toml` of this package"),
                None => format!("add `{first}` to the dependencies in `asterion.toml`"),
            });
        }
        if let Some(advice) = elsewhere::right_module(self.program, self.file, import, place) {
            return advice.on(report);
        }
        let report = suggest::did_you_mean(report, path, modules.importable_from(self.file));
        if modules.starts_an_import(self.file, first) {
            return report;
        }
        self.explain_first_part(report, first)
    }

    /// Says what the first part of an import names, and suggests a close name for it.
    fn explain_first_part(&self, report: Report, first: &str) -> Report {
        let modules = self.program.modules;
        let had_suggestion = !report.notes().is_empty();
        let mut report = report.note(
            "the first part of an import names a module of this package, a dependency listed \
             under `[dependencies]` in `asterion.toml`, or `std`",
        );
        let dependencies = modules.dependency_names(self.file);
        if !dependencies.is_empty() {
            report = report.note(format!(
                "this package depends on: {}",
                dependencies.join(", ")
            ));
        }
        if had_suggestion {
            return report;
        }
        let mut names = dependencies;
        names.extend(
            modules
                .importable_from(self.file)
                .filter_map(|path| path.split('/').next().map(str::to_owned)),
        );
        suggest::did_you_mean(report, first, names.into_iter())
    }

    /// Finds `name` in the module `file`, if this module may use it.
    fn importable(
        &self,
        module: Module<'_>,
        name: Symbol,
        place: Location,
    ) -> Result<Item, Box<Report>> {
        let file = module.file;
        let tree = (self.program.trees)(file);
        let text = self.program.text(name);
        let items = tree.items.iter();
        let mut named = items.filter(|item| item.id.name == name && item.has_own_name());
        let is_for_all = |item: &&Item| !self.program.is_internal(item, self.file);
        let Some(item) = named.next().filter(is_for_all) else {
            return Err(Box::new(self.not_declared(module, name, place)));
        };
        if item.visibility == Visibility::Private {
            return Err(Box::new(private(item, &text, place)));
        }
        let modules = self.program.modules;
        let is_same_package = modules.package_of(file) == modules.package_of(self.file);
        if item.visibility == Visibility::Package && !is_same_package {
            return Err(Box::new(other_package(item, &text, place)));
        }
        if let Some(denial) = modules.effect_without_target(self.file, file, &text) {
            return Err(Box::new(denial.report(place)));
        }
        Ok(item.clone())
    }

    fn not_declared(&self, module: Module<'_>, name: Symbol, place: Location) -> Report {
        let text = self.program.text(name);
        let missing = Missing {
            program: self.program,
            from: self.file,
            name,
            imported: Some(place),
        };
        if let Some(part) = missing.part_of(module.path, module.file) {
            let message = format!("`{text}` cannot be imported on its own");
            return Report::new(SpecRule::TYP_40, place, message).hint(part);
        }
        let message = format!("`{}` does not declare `{text}`", module.path);
        let report = Report::new(SpecRule::MOD_08, place, message);
        let (program, file) = (&self.program, module.file);
        if let Some(called) = other_names::called_in(file, &text, program, self.file) {
            return report.note(called);
        }
        if let Some(advice) = missing.advice() {
            return advice.on(report);
        }
        let names = other_names::names_of(file, program, self.file);
        suggest::nearest(report, &text, &names, Listing::Few)
    }
}

/// The module that an import names.
#[derive(Clone, Copy)]
struct Module<'tree> {
    path: &'tree str,
    file: FileId,
}

/// The report about using a declaration that belongs to another module alone.
pub(crate) fn private(item: &Item, name: &str, place: Location) -> Report {
    let declared = Location::node(item.id, item.name);
    Report::new(
        SpecRule::MOD_10,
        place,
        format!("`{name}` is private to its module"),
    )
    .label(declared, "declared here without `pub`")
    .note("to use it in other modules of this package, write `pub(pkg)` before it")
    .fix(Fix::new(
        format!("write `pub(pkg)` before `{name}` where it is declared"),
        Edit::Insert {
            location: Location::node(item.id, NodeId::ROOT),
            side: Edge::Before,
            text: "pub(pkg) ".to_owned(),
        },
    ))
}

/// The report about using a declaration that belongs to another package alone (PKG-06).
pub(crate) fn other_package(item: &Item, name: &str, place: Location) -> Report {
    let declared = Location::node(item.id, item.name);
    Report::new(
        SpecRule::PKG_06,
        place,
        format!("`{name}` can only be used inside of its package"),
    )
    .label(declared, "declared here with `pub(pkg)`")
    .note("to use it in other packages, write `pub` before it")
}

/// What the name of a declaration stands for.
pub(crate) fn definition(item: &Item) -> Definition {
    let id = item.id;
    match item.kind {
        ItemKind::Type(..) => Definition::Type(id),
        ItemKind::Trait => Definition::Trait(id),
        ItemKind::Effect(_) | ItemKind::EffectAlias => Definition::Effect(id),
        ItemKind::Const => Definition::Const(id),
        ItemKind::Function
        | ItemKind::ExternFunction(_)
        | ItemKind::TraitFunction { .. }
        | ItemKind::ImplFunction
        // The names of tests and implementations cannot be written in code.
        | ItemKind::Impl
        | ItemKind::Test => Definition::Function(id),
    }
}

/// An import that only a test file can have.
fn for_tests(why: OnlyForTests, path: &str, place: Location) -> Report {
    match why {
        OnlyForTests::TestFile => Report::new(
            SpecRule::MOD_03,
            place,
            format!("`{path}` is a test file, and only test files can import it"),
        )
        .note("a test file has a name that ends in `_test`, or is in `tests/`"),
        OnlyForTests::Dependency => {
            let first = path.split_once('/').map_or(path, |(first, _)| first);
            Report::new(
                SpecRule::PKG_18,
                place,
                format!("`{first}` is a dependency for tests, and only test files can import it"),
            )
            .note(format!(
                "to use it everywhere, move `{first}` from `[dev_dependencies]` to \
                 `[dependencies]` in `asterion.toml`"
            ))
        }
    }
}

/// An error about the layers of a package (PKG-09).
fn layer_denial(denial: LayerDenial, place: Location) -> Report {
    match denial {
        LayerDenial::Unlayered { module } => Report::new(
            SpecRule::PKG_09,
            place,
            format!("the module `{module}` is in no layer"),
        )
        .note(format!(
            "add `{module}` to `modules` of a layer under `[layers]` in `asterion.toml`"
        )),
        LayerDenial::Uses { layer, target } => Report::new(
            SpecRule::PKG_09,
            place,
            format!("the layer `{layer}` cannot import from the layer `{target}`"),
        )
        .note(format!(
            "add `{target}` to `uses` of `{layer}` in `[layers]` in `asterion.toml`"
        )),
        LayerDenial::Package { layer, package } => Report::new(
            SpecRule::PKG_09,
            place,
            format!("the layer `{layer}` cannot import the dependency `{package}`"),
        )
        .note(format!(
            "add `{package}` to `packages` of `{layer}` in `[layers]` in `asterion.toml`"
        )),
        LayerDenial::ForeignOutside => Report::new(
            SpecRule::PKG_09,
            place,
            "this module is in no layer, so it cannot contain `extern` declarations",
        )
        .note("move the declaration to a module of a layer with `foreign = true`"),
        LayerDenial::Foreign { layer } => Report::new(
            SpecRule::PKG_09,
            place,
            format!("the layer `{layer}` cannot contain `extern` declarations"),
        )
        .note(format!(
            "set `foreign = true` on `{layer}` in `[layers]` in `asterion.toml`, or move the \
             declaration to a layer that has it"
        )),
    }
}
