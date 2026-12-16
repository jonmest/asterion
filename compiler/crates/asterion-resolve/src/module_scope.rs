//! The names that a module declares and imports (section 3 of the modules chapter).

use asterion_diag::{Diagnostics, Location, Report};
use asterion_span::{Anchor, FileId, NodeId, Symbol, UnorderedMap};
use asterion_spec::SpecRule;

use crate::item_tree::{Abstraction, Import, Item, ItemKind, ItemTree, TypeShape, Visibility};
use crate::names::{Constructor, Definition, Program};
use crate::suggest::did_you_mean;

/// The names that a module declares and imports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleScope {
    definitions: UnorderedMap<Symbol, Definition>,
    constructors: UnorderedMap<Symbol, Vec<Constructor>>,
    /// All names, in the order in which they were added.
    names: Vec<Symbol>,
}

impl ModuleScope {
    pub(crate) fn find(&self, name: Symbol) -> Option<Definition> {
        self.definitions.get(&name).copied()
    }

    /// The constructors called `name`. A type comes before variants (MOD-28).
    pub(crate) fn constructors(&self, name: Symbol) -> &[Constructor] {
        let found = self.constructors.get(&name).map_or(&[][..], Vec::as_slice);
        let is_type = |constructor: &Constructor| matches!(constructor, Constructor::Type(_));
        match found.iter().position(is_type) {
            Some(index) => found.get(index..=index).unwrap_or_default(),
            None => found,
        }
    }

    pub(crate) fn names(&self) -> &[Symbol] {
        &self.names
    }
}

/// Finds the names that the module in `file` can use, and reports imports that do not work.
pub fn module_scope(file: FileId, program: &Program<'_>) -> (ModuleScope, Diagnostics) {
    let mut builder = Builder {
        file,
        program: *program,
        scope: ModuleScope {
            definitions: UnorderedMap::default(),
            constructors: UnorderedMap::default(),
            names: Vec::new(),
        },
        places: UnorderedMap::default(),
        diagnostics: Diagnostics::default(),
    };
    let tree = (program.trees)(file);
    for item in &tree.items {
        builder.declare(item);
    }
    for import in &tree.imports {
        builder.import(import, tree);
    }
    (builder.scope, builder.diagnostics)
}

struct Builder<'a> {
    file: FileId,
    program: Program<'a>,
    scope: ModuleScope,
    /// Where each name comes from.
    places: UnorderedMap<Symbol, Location>,
    diagnostics: Diagnostics,
}

impl Builder<'_> {
    fn declare(&mut self, item: &Item) {
        let place = Location::Node(Anchor {
            item: item.id,
            node: item.name,
        });
        let name = item.id.name;
        if item.kind == ItemKind::Test {
            self.check_test_name(item, place);
        } else if item.kind != ItemKind::Impl && item.name != NodeId::ROOT {
            self.add(name, definition(item), place, SpecRule::MOD_29);
            self.add_constructors(item);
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
            self.diagnostics.error(report);
            return;
        }
        self.places.insert(name, place);
        self.scope.definitions.insert(name, definition);
        self.scope.names.push(name);
    }

    /// Makes the constructors of a type available together with the type (MOD-28).
    fn add_constructors(&mut self, item: &Item) {
        let ItemKind::Type(shape, abstraction) = &item.kind else {
            return;
        };
        // [MOD-14]
        if *abstraction == Abstraction::Opaque && item.id.file != self.file {
            return;
        }
        let constructors = match shape {
            TypeShape::Record | TypeShape::Other => {
                vec![(item.id.name, Constructor::Type(item.id))]
            }
            TypeShape::Sum(variants) => {
                let variant = |&name| (name, Constructor::Variant { of: item.id, name });
                variants.iter().map(variant).collect()
            }
        };
        for (name, constructor) in constructors {
            let known = self.scope.constructors.get(&name).cloned();
            let mut all = known.unwrap_or_default();
            if !all.contains(&constructor) {
                all.push(constructor);
            }
            self.scope.constructors.insert(name, all);
            self.scope.names.push(name);
        }
    }

    fn import(&mut self, import: &Import, tree: &ItemTree) {
        let at = |node| {
            let item = tree.imports_id;
            Location::Node(Anchor { item, node })
        };
        // Without a name, the parser has already reported an error.
        let Some(binding) = import.binding else {
            return;
        };
        let module = self.program.modules.find(&import.path);
        let definition = match module {
            Some(file) => Definition::Module(file),
            None => Definition::Error(
                self.diagnostics
                    .error(self.unknown_module(import, at(import.node))),
            ),
        };
        self.add(binding, definition, at(import.node), SpecRule::MOD_08);
        for imported in &import.names {
            let place = at(imported.node);
            let item = module.map(|file| self.importable(file, imported.name, place));
            let definition = match item {
                Some(Ok(item)) => {
                    self.add_constructors(&item);
                    self::definition(&item)
                }
                Some(Err(report)) => Definition::Error(self.diagnostics.error(*report)),
                None => definition,
            };
            self.add(imported.name, definition, place, SpecRule::MOD_08);
        }
    }

    fn unknown_module(&self, import: &Import, place: Location) -> Report {
        let path = &import.path;
        let report = Report::new(
            SpecRule::MOD_08,
            place,
            format!("there is no module `{path}`"),
        );
        let paths = self.program.modules.iter().map(|(path, _)| path.to_owned());
        did_you_mean(report, path, paths)
    }

    /// Finds `name` in the module `file`, if this module may use it.
    fn importable(&self, file: FileId, name: Symbol, place: Location) -> Result<Item, Box<Report>> {
        let tree = (self.program.trees)(file);
        let text = self.program.text(name);
        let Some(item) = tree.named(name) else {
            return Err(Box::new(self.not_declared(tree, name, place)));
        };
        if item.visibility == Visibility::Private {
            return Err(Box::new(private(item, &text, place)));
        }
        Ok(item.clone())
    }

    fn not_declared(&self, tree: &ItemTree, name: Symbol, place: Location) -> Report {
        let text = self.program.text(name);
        let owner = tree.items.iter().find(|item| {
            matches!(&item.kind, ItemKind::Type(TypeShape::Sum(variants), _) if variants.contains(&name))
        });
        if let Some(owner) = owner {
            let owner = self.program.text(owner.id.name);
            return Report::new(
                SpecRule::MOD_28,
                place,
                format!("`{text}` is a variant; import its type `{owner}` instead"),
            );
        }
        let message = format!("that module does not declare `{text}`");
        let report = Report::new(SpecRule::MOD_08, place, message);
        let visible = tree.items.iter();
        let visible = visible.filter(|item| item.visibility != Visibility::Private);
        did_you_mean(
            report,
            &text,
            visible.map(|item| self.program.text(item.id.name)),
        )
    }
}

/// The report about using a declaration that belongs to another module alone.
pub(crate) fn private(item: &Item, name: &str, place: Location) -> Report {
    let declared = Location::Node(Anchor {
        item: item.id,
        node: item.name,
    });
    Report::new(
        SpecRule::MOD_10,
        place,
        format!("`{name}` is private to its module"),
    )
    .label(declared, "declared here without `pub`")
    .note("to use it in other modules of this package, write `pub(pkg)` before it")
}

/// What the name of a declaration stands for.
pub(crate) fn definition(item: &Item) -> Definition {
    let id = item.id;
    match item.kind {
        ItemKind::Type(..) => Definition::Type(id),
        ItemKind::Trait => Definition::Trait(id),
        ItemKind::Effect(_) | ItemKind::EffectAlias => Definition::Effect(id),
        ItemKind::Const => Definition::Const(id),
        // The names of tests and implementations cannot be written in code.
        ItemKind::Function | ItemKind::ExternFunction | ItemKind::Impl | ItemKind::Test => {
            Definition::Function(id)
        }
    }
}
