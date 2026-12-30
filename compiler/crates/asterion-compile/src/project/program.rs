//! A program: all of its files, and the steps after parsing.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use asterion_check::UnfinishedKind;
use asterion_core::Program;
use asterion_diag::Diagnostics;
use asterion_resolve::{
    Item, ItemTree, Layer, Mentions, Modules, Offer, PackageId, PackageTargets, SignatureKind,
    TraitNames,
};
use asterion_span::{Anchor, FileId, ItemId, Symbol, SymbolTable, UnorderedMap, UnorderedSet};

use crate::code::text::packed::ReadPacked;
use crate::compilation::{Unfinished, Wanted};
use crate::files::{Dependency, File, Origin, Used};
use crate::library::LeftOut;
use crate::project::checking::{self, FindChecked, Known};
use crate::project::library::reuse::Reuse;
use crate::project::library::{Found, LibraryFiles};
use crate::project::{Prepared, Resolved};
use crate::start;
use crate::surface::{self, Apis, Surface, View};
use crate::trust::{self, Audit, Audited};
use crate::warnings::{copies, outside, parts, unreached};

/// The files of a program after parsing.
pub(crate) struct Project<'program> {
    pub(crate) symbols: &'program SymbolTable,
    pub(crate) library: &'program LibraryFiles,
    /// The files of the program itself, and of the packages that it needs.
    pub(crate) others: Vec<File>,
    pub(crate) packages: Vec<Link>,
    /// Reads the files that `std/system/embed` puts into the program (PRG-54).
    pub(crate) packed: &'program ReadPacked<'program>,
    pub(crate) wanted: Wanted,
    /// The modules of the standard library that are only there for messages.
    pub(crate) left_out: &'program [LeftOut],
    pub(crate) looked_at: LookedAt,
}

/// Which code a project is about.
pub(crate) enum LookedAt {
    /// The files outside of the standard library.
    Program,
    /// The standard library itself. The files outside of it are its own with another text, and stand
    /// for those that have the same number. These files get an index.
    Library(Vec<FileId>),
}

impl LookedAt {
    /// The package whose code the warnings are about.
    pub(crate) fn package(&self) -> PackageId {
        match self {
            Self::Program => PackageId::PROGRAM,
            Self::Library(_) => PackageId::LIBRARY,
        }
    }
}

/// What a package is called, and what it may import.
pub(crate) struct Link {
    pub(crate) package: PackageId,
    pub(crate) name: Option<String>,
    pub(crate) line: Option<String>,
    pub(crate) dependencies: Vec<Dependency>,
    pub(crate) layers: Vec<Layer>,
    pub(crate) targets: PackageTargets,
    pub(crate) offers: Vec<Offer>,
}

/// What a project without errors becomes.
pub(crate) struct Compiled {
    pub(crate) program: Program,
    pub(crate) surface: Surface,
    /// Its APIs, as other programs see them (PRG-25).
    pub(crate) apis: Apis,
    pub(crate) audit: Vec<Audited>,
    /// The system effects that each declaration of a dependency gives (PKG-11).
    pub(crate) given: UnorderedMap<ItemId, Vec<String>>,
    /// The public functions, values, and implementations of the program itself.
    pub(crate) public: Vec<ItemId>,
    /// The system effects in the row of `main` (PRG-03).
    pub(crate) effects: Vec<String>,
    pub(crate) unfinished: Vec<Unfinished>,
}

impl Project<'_> {
    /// The names of these packages with the versions that they are compatible with. The program
    /// itself, the standard library, and packages without a version are left out.
    fn lines_of(&self, packages: &BTreeSet<PackageId>) -> BTreeMap<String, String> {
        let all = self.packages.iter();
        let named = all
            .filter(|link| link.package != PackageId::PROGRAM && packages.contains(&link.package));
        let lines = named.filter_map(|link| Some((link.name.clone()?, link.line.clone()?)));
        lines.collect()
    }

    /// The steps after checking each declaration.
    pub(super) fn finish(
        &self,
        whole: &Whole<'_>,
        found: &mut Vec<Diagnostics>,
    ) -> Option<Compiled> {
        let (known, own, checked) = (whole.known, whole.own, whole.checked);
        checking::check_together(known, whole.declarations, checked, found);
        if !checking::has_errors(found) {
            found.push(outside::warnings(self, known.program, own, checked));
            found.push(unreached::warnings(self, own, checked));
            found.push(parts::warnings(self, whole.modules, own));
        }
        // Any declaration knows the names of the prelude.
        let any = own.last().copied().or_else(|| whole.library.first())?;
        let context = known.context(&any);
        let main = start::check(&context, whole.checked, found);
        if checking::has_errors(found) {
            return None;
        }
        let mut surface = self.surface(whole);
        let apis = self.apis(whole);
        let all = own.iter();
        let all = all.map(|declaration| (declaration.item, declaration.signature));
        let all = whole.library.headers().chain(all);
        let Audit {
            own,
            packages,
            public,
            given,
        } = trust::audit(self, whole.modules, &context, all);
        surface.system_effects = own;
        let effects = main
            .as_ref()
            .map(|main| trust::of_main(self, &context, whole.checked, main.function()));
        let main = main.and_then(|main| start::lower(self, &main, &context, found));
        let mut program = self.lower_all(whole, main, &context, found);
        program.async_effect = context.async_effect();
        program.waiting_effects = start::waiting_effects(&program, &context);
        (!checking::has_errors(found)).then_some(Compiled {
            program,
            surface,
            apis,
            audit: packages,
            given,
            public,
            effects: effects.unwrap_or_default(),
            unfinished: self.unfinished(whole),
        })
    }

    /// The steps after checking each declaration of the standard library itself. It has no `main`,
    /// and nobody runs it alone, so its Core is only made to find what cannot be compiled, and the
    /// result is always `None`.
    pub(super) fn finish_library(
        &self,
        whole: &Whole<'_>,
        earlier: &Found,
        found: &mut Vec<Diagnostics>,
    ) -> Option<Compiled> {
        found.extend(earlier.lower.iter().cloned());
        checking::check_together(whole.known, whole.declarations, whole.checked, found);
        if checking::has_errors(found) {
            return None;
        }
        found.push(unreached::warnings(self, whole.declarations, whole.checked));
        found.push(parts::warnings(self, whole.modules, whole.declarations));
        let core = &mut Program::default();
        let lowered = self.lower(whole.known, whole.own, whole.checked, core);
        found.extend(lowered.found);
        if self.wanted == Wanted::Problems && whole.own.is_empty() {
            found.push(self.copies_in_library(whole));
        }
        None
    }

    /// The changes of arrays in the library that copy. Finding them takes the Core of all of it, for which an editor
    /// does not wait.
    fn copies_in_library(&self, whole: &Whole<'_>) -> Diagnostics {
        let changed = whole.library.core();
        let copies = |item: ItemId| {
            let mut refusals = changed.refusals.iter();
            refusals.any(|refusal| refusal.function == item && refusal.is_worth_saying())
        };
        // The Core of the library does not say where it is in the code. What it is made from again is the same.
        let declarations = whole.declarations.iter();
        let declarations = declarations.filter(|declaration| copies(declaration.item));
        let declarations: Vec<_> = declarations.copied().collect();
        let again = &mut Program::default();
        let lowered = self.lower(whole.known, &declarations, whole.checked, again);
        let is_test_file = |file| whole.modules.is_test_file(file);
        copies::warnings(self, &changed, &lowered.places, &is_test_file)
    }

    /// Where the program uses `echo` and `todo` or has a hole, without its tests (PRG-77).
    fn unfinished(&self, whole: &Whole<'_>) -> Vec<Unfinished> {
        let modules = whole.known.program.modules;
        let is_test = |declaration: &&Resolved<'_>| {
            declaration.signature.kind == SignatureKind::Test
                || modules.is_test_file(declaration.item.file)
        };
        let declarations = whole.own.iter().filter(|declaration| !is_test(declaration));
        let mut found = Vec::new();
        for Resolved { item, .. } in declarations {
            let checked = (whole.checked)(*item).into_iter();
            let uses = checked.flat_map(|checked| &checked.unfinished);
            for used in uses {
                let node = used.node;
                let place = self.file(item.file).line(Anchor { item: *item, node });
                found.push(Unfinished {
                    name: match used.kind {
                        UnfinishedKind::Function(name) => self.text(name),
                        UnfinishedKind::Hole(name) => {
                            let name = name.map(|name| self.text(name));
                            format!("?{}", name.unwrap_or_default())
                        }
                    },
                    place: place.unwrap_or_default(),
                });
            }
        }
        found
    }

    /// What other packages can see of the program (PKG-14).
    fn surface(&self, whole: &Whole<'_>) -> Surface {
        let named = RefCell::default();
        let view = View {
            project: self,
            named: &named,
            modules: whole.modules,
            signatures: &|item| (whole.known.signatures)(item),
        };
        let mut surface = Surface::default();
        for declaration in whole.own {
            view.add(declaration.item, declaration.signature, &mut surface);
        }
        surface.dependencies = self.lines_of(&named.take());
        surface
    }

    /// What other programs see of the APIs of the program (PRG-25).
    fn apis(&self, whole: &Whole<'_>) -> Apis {
        let named = RefCell::default();
        let view = View {
            project: self,
            named: &named,
            modules: whole.modules,
            signatures: &|item| (whole.known.signatures)(item),
        };
        surface::apis(view, whole.own)
    }

    /// Which module is where, and which package may import which.
    pub(crate) fn modules(&self) -> Modules {
        let mut modules = Modules::default();
        let all = self.others.iter().chain(&self.library.modules);
        // A changed prelude is no module either.
        let all = all.filter(|file| file.id != self.library.prelude.id);
        for file in all {
            match file.origin {
                Origin::Source => modules.insert_into(file.package, file.module.clone(), file.id),
                Origin::Tests => {
                    modules.insert_test_into(file.package, file.module.clone(), file.id)
                }
                Origin::Example => {
                    modules.insert_example_into(file.package, file.id);
                    None
                }
            };
        }
        modules.add_to_library(self.library.prelude.id);
        for module in self.left_out {
            modules.leave_out(module.module, module.id);
        }
        for link in &self.packages {
            if let Some(name) = &link.name {
                modules.name(link.package, name.clone());
            }
            if !link.layers.is_empty() {
                modules.set_layers(link.package, link.layers.clone());
            }
            modules.set_targets(link.package, link.targets.clone());
            modules.offer(link.package, &link.offers);
            for dependency in &link.dependencies {
                let on = PackageId::at(dependency.package);
                let name = dependency.name.clone();
                match dependency.used {
                    Used::Everywhere => modules.depend(link.package, name, on),
                    Used::InTests => modules.depend_for_tests(link.package, name, on),
                }
            }
        }
        modules.pass_on(&|file| self.tree(file), self.symbols);
        modules
    }

    /// The text of a name.
    pub(crate) fn text(&self, symbol: Symbol) -> String {
        self.symbols.text(symbol)
    }

    /// Looks up a declaration.
    pub(crate) fn item(&self, id: ItemId) -> Option<&Item> {
        self.file(id.file).tree.item(id)
    }

    /// What every step needs to know about the names of the whole program.
    pub(crate) fn names<'program>(
        &'program self,
        modules: &'program Modules,
        trees: &'program dyn Fn(FileId) -> &'program ItemTree,
        mentions: &'program Mentions<'program>,
        trait_names: &'program TraitNames,
    ) -> asterion_resolve::Program<'program> {
        asterion_resolve::Program {
            symbols: self.symbols,
            modules,
            trees,
            mentions,
            trait_names,
        }
    }

    /// The files outside of the standard library, or those that stand for one of its files.
    pub(super) fn own_files(&self) -> UnorderedSet<FileId> {
        let mut own = UnorderedSet::default();
        for file in &self.others {
            own.insert(file.id);
        }
        own
    }

    /// The files that get an index.
    pub(crate) fn indexed(&self) -> Vec<&File> {
        match &self.looked_at {
            LookedAt::Program => self.others.iter().collect(),
            LookedAt::Library(files) => files.iter().map(|file| self.file(*file)).collect(),
        }
    }

    /// All files, those of the standard library first.
    pub(crate) fn files(&self) -> impl Iterator<Item = &File> {
        self.library.iter().chain(&self.others)
    }

    /// The module of the standard library in the file `id`, if the program does not reach it.
    fn left_out(&self, id: FileId) -> Option<&LeftOut> {
        self.left_out.iter().find(|module| module.id == id)
    }

    /// Whether an import of the program names a module that is only there for messages.
    pub(crate) fn imports_left_out(&self) -> bool {
        let mut imports = self.others.iter().flat_map(|file| &file.tree.imports);
        imports.any(|import| {
            let mut left_out = self.left_out.iter();
            left_out.any(|module| module.module == import.path)
        })
    }

    /// What a file declares and imports.
    pub(crate) fn tree(&self, id: FileId) -> &ItemTree {
        if let Some(file) = self.reached_file(id) {
            return &file.tree;
        }
        let left_out = self.left_out(id);
        let tree = left_out.and_then(|module| module.tree(self.symbols));
        tree.unwrap_or(&self.library.prelude.tree)
    }

    /// Whether a name can occur in a file. It surely does not in a module that the program does not
    /// reach and whose text is without it.
    pub(crate) fn mentions(&self, id: FileId, name: &str) -> bool {
        let left_out = self.left_out(id);
        left_out.is_none_or(|module| module.mentions(name))
    }

    pub(crate) fn file(&self, id: FileId) -> &File {
        self.reached_file(id).unwrap_or(&self.library.prelude)
    }

    /// A file that is no module that was left out.
    fn reached_file(&self, id: FileId) -> Option<&File> {
        let mut others = self.others.iter();
        let own = others.find(|file| file.id == id);
        own.or_else(|| self.library.find(id))
    }
}

/// What the steps after checking need to know about the whole program.
pub(super) struct Whole<'program> {
    pub(super) known: Known<'program>,
    pub(super) modules: &'program Modules,
    /// The declarations that the steps about all of them look at, those of the standard library first.
    /// They are only there if that makes a difference.
    pub(super) declarations: &'program [Resolved<'program>],
    /// Those outside of the standard library.
    pub(super) own: &'program [Resolved<'program>],
    pub(super) reuse: Reuse,
    pub(super) library: &'program Prepared,
    pub(super) checked: &'program FindChecked<'program>,
}
