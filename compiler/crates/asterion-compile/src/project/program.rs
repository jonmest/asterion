//! A program: all of its files, and the steps after parsing.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::iter;

use asterion_check::Context;
use asterion_core::Program;
use asterion_diag::Diagnostics;
use asterion_resolve::{
    EffectNames, Item, ItemTree, Layer, Mentions, ModuleScope, Modules, Offer, PackageId,
    PackageTargets, SignatureKind,
};
use asterion_span::{Anchor, FileId, ItemId, Symbol, SymbolTable, UnorderedSet};

use crate::code::scans::known;
use crate::code::text::packed::ReadPacked;
use crate::compilation::Unfinished;
use crate::files::{Dependency, File, Origin, Used};
use crate::library::LeftOut;
use crate::project::checking::{self, FindChecked, Known};
use crate::project::completion::Kept;
use crate::project::declarations::Resolution;
use crate::project::index::{self, Index};
use crate::project::library::Found;
use crate::project::reuse::{self, Reuse};
use crate::project::{Prepared, Resolved};
use crate::surface::{self, Apis, Surface, View};
use crate::trust::{self, Audit, Audited};
use crate::warnings::{copies, outside, parts, unreached, unused};
use crate::{clashes, start};

/// The files of a program after parsing.
pub(crate) struct Project<'program> {
    pub(crate) symbols: &'program SymbolTable,
    pub(crate) prelude: &'program File,
    /// The other modules of the standard library.
    pub(crate) library: &'program [File],
    /// The files of the program itself, and of the packages that it needs.
    pub(crate) others: Vec<File>,
    pub(crate) packages: Vec<Link>,
    /// Reads the files that `std/packed` puts into the program (PRG-54).
    pub(crate) packed: &'program ReadPacked<'program>,
    /// Whether its code notes where the program was (CMD-03).
    pub(crate) has_coverage: bool,
    /// The modules of the standard library that are only there for messages.
    pub(crate) left_out: Vec<LeftOut>,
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
    /// The public functions of the program itself, in declaration order.
    pub(crate) public_functions: Vec<ItemId>,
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

    /// Runs all steps after parsing. Adds problems to `found`, and returns the program if none of
    /// them is an error. What `library` found out about the standard library alone is used where
    /// the program cannot change it.
    /// With `index`, also fills it with what is at each place of the code.
    pub(crate) fn compile(
        &self,
        library: &Prepared,
        found: &mut Vec<Diagnostics>,
        mut index: Option<&mut Index>,
    ) -> Option<Compiled> {
        if let Some(clashes) = clashes::of_files(self) {
            found.push(clashes);
            return None;
        }
        let modules = self.modules();
        let tree = |file| self.tree(file);
        let mentions = |file, name: &str| self.mentions(file, name);
        let program = self.names(&modules, &tree, &mentions);
        let own_files = self.own_files();
        let earlier = library.found.without(&own_files);
        let scopes = self.own_scopes(&earlier, program, found);
        let resolution = self.resolve_own(library, &scopes, program, found);
        found.extend(earlier.resolve.iter().cloned());
        let mut declarations = library.declarations(&own_files);
        let prelude = library.scopes.first();
        let own = resolution.views(self.others.iter(), &scopes, prelude, self.prelude.id);
        declarations.extend(&own);
        found.push(unused::parameters(self, &declarations));
        let signatures = checking::signatures(&declarations);
        let find = |item| signatures.get(&item).copied();
        let known = Known {
            program,
            signatures: &find,
            implementations: &checking::implementations(&declarations),
        };
        let reuse = self.reuse(known, &own, library);
        let checked = match reuse {
            Reuse::Checked => {
                found.extend(earlier.check.iter().cloned());
                checking::check_code(known, &own, found)
            }
            Reuse::Again => checking::check_code(known, &declarations, found),
        };
        let compiled = {
            let in_library = |item| library.checked(item, &own_files);
            let checked_of = |item| checked.get(&item).or_else(|| in_library(item));
            if let Some(slot) = index.as_deref_mut() {
                *slot = index::build(self, known, &declarations, &checked_of);
            }
            let whole = Whole {
                known,
                modules: &modules,
                declarations: &declarations,
                own: &own,
                reuse,
                library,
                checked: &checked_of,
            };
            match self.looked_at {
                LookedAt::Program => self.finish(&whole, found),
                LookedAt::Library(_) => self.finish_library(&whole, &earlier, found),
            }
        };
        if let Some(index) = index {
            let mut kept = Kept::new(modules, scopes, resolution);
            kept.checked = checked;
            index.kept = Some(kept);
        }
        compiled
    }

    /// Whether what the checker found out about the standard library holds with `own`.
    fn reuse(&self, known: Known<'_>, own: &[Resolved<'_>], library: &Prepared) -> Reuse {
        match self.looked_at {
            LookedAt::Program => reuse::decide(known, own, &library.trait_functions),
            LookedAt::Library(_) => Reuse::Checked,
        }
    }

    /// The names that each file outside of the standard library declares and imports.
    fn own_scopes(
        &self,
        library: &Found,
        program: asterion_resolve::Program<'_>,
        found: &mut Vec<Diagnostics>,
    ) -> Vec<ModuleScope> {
        found.push(clashes::of(self));
        found.push(asterion_resolve::import_cycles(&program));
        found.extend(library.scopes.iter().cloned());
        self.scopes(self.others.iter(), program, found)
    }

    /// Resolves the files outside of the standard library, whose names are `scopes`.
    fn resolve_own<'names>(
        &self,
        library: &'names Prepared,
        scopes: &'names [ModuleScope],
        program: asterion_resolve::Program<'names>,
        found: &mut Vec<Diagnostics>,
    ) -> Resolution {
        let prelude = library.scopes.first();
        let (mut resolution, problems) = self.resolve(self.others.iter(), scopes, prelude, program);
        found.extend(problems);
        // A name for several effects is replaced by its effects everywhere (EFF-37).
        let all = library
            .resolution
            .signatures()
            .chain(resolution.signatures());
        let names = EffectNames::new(all);
        resolution.expand(&names);
        resolution
    }

    /// The steps after checking each declaration.
    fn finish(&self, whole: &Whole<'_>, found: &mut Vec<Diagnostics>) -> Option<Compiled> {
        let Whole { known, .. } = *whole;
        checking::check_together(known, whole.declarations, whole.checked, found);
        if !checking::has_errors(found) {
            found.push(outside::warnings(
                self,
                known.program,
                whole.own,
                whole.checked,
            ));
            found.push(unreached::warnings(self, whole.own, whole.checked));
            found.push(parts::warnings(self, whole.modules, whole.own));
        }
        let context = known.context(whole.declarations.last()?);
        let main = start::check(&context, whole.checked, found);
        if checking::has_errors(found) {
            return None;
        }
        let mut surface = self.surface(whole);
        let apis = self.apis(whole);
        let all = whole.declarations.iter();
        let all = all.map(|declaration| (declaration.item, declaration.signature));
        let Audit {
            own,
            packages,
            public_functions,
        } = trust::audit(self, whole.modules, &context, all);
        surface.system_effects = own;
        let effects = main
            .as_ref()
            .map(|main| trust::of_main(self, &context, whole.checked, main.function()));
        let main = main.and_then(|main| start::lower(self, &main, &context, found));
        let mut program = self.lower_all(whole, &context, found);
        program.main = main;
        program.async_effect = context.async_effect();
        program.waiting_effects = start::waiting_effects(&program, &context);
        (!checking::has_errors(found)).then_some(Compiled {
            program,
            surface,
            apis,
            audit: packages,
            public_functions,
            effects: effects.unwrap_or_default(),
            unfinished: self.unfinished(whole),
        })
    }

    /// The steps after checking each declaration of the standard library itself. It has no `main`,
    /// and nobody runs it alone, so its Core is only made to find what cannot be compiled, and the
    /// result is always `None`.
    fn finish_library(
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
        None
    }

    /// Where the program uses `echo` and `todo`, without its tests (PRG-77).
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
                    name: self.text(used.name),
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
        for declaration in whole.declarations {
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
        surface::apis(view, whole.declarations)
    }

    /// Turns all declarations into Core, and runs the steps that look at all of it.
    fn lower_all(
        &self,
        whole: &Whole<'_>,
        context: &Context<'_>,
        found: &mut Vec<Diagnostics>,
    ) -> Program {
        let mut program = Program::default();
        let lowered = match whole.reuse {
            Reuse::Checked => {
                found.extend(whole.library.found.lower.iter().cloned());
                program.clone_from(&whole.library.program);
                self.lower(whole.known, whole.own, whole.checked, &mut program)
            }
            Reuse::Again => {
                self.lower(whole.known, whole.declarations, whole.checked, &mut program)
            }
        };
        found.extend(lowered.found);
        program.known = known::find(&program, context);
        let program = program.with_functions_for_types().with_ordered_values();
        let changed = program.arrays_changed_in_place();
        let is_test_file = |file| whole.known.program.modules.is_test_file(file);
        found.push(copies::warnings(
            self,
            &changed,
            &lowered.places,
            &is_test_file,
        ));
        changed.program
    }

    /// Which module is where, and which package may import which.
    pub(crate) fn modules(&self) -> Modules {
        let mut modules = Modules::default();
        let all = self.others.iter().chain(self.library);
        // A changed prelude is no module either.
        let all = all.filter(|file| file.id != self.prelude.id);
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
        modules.add_to_library(self.prelude.id);
        for module in &self.left_out {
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
    ) -> asterion_resolve::Program<'program> {
        asterion_resolve::Program {
            symbols: self.symbols,
            modules,
            trees,
            mentions,
        }
    }

    /// The files outside of the standard library, or those that stand for one of its files.
    fn own_files(&self) -> UnorderedSet<FileId> {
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
        let library = iter::once(self.prelude).chain(self.library);
        library.chain(&self.others)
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
        let left_out = self.left_out(id);
        let tree = left_out.and_then(|module| module.tree(self.symbols));
        tree.unwrap_or_else(|| &self.file(id).tree)
    }

    /// Whether a name can occur in a file. It surely does not in a module that the program does not
    /// reach and whose text is without it.
    pub(crate) fn mentions(&self, id: FileId, name: &str) -> bool {
        let left_out = self.left_out(id);
        left_out.is_none_or(|module| module.mentions(name))
    }

    pub(crate) fn file(&self, id: FileId) -> &File {
        let mut files = self.others.iter().chain(self.library);
        files.find(|file| file.id == id).unwrap_or(self.prelude)
    }
}

/// What the steps after checking need to know about the whole program.
struct Whole<'program> {
    known: Known<'program>,
    modules: &'program Modules,
    /// All declarations, those of the standard library first.
    declarations: &'program [Resolved<'program>],
    /// Those outside of the standard library.
    own: &'program [Resolved<'program>],
    reuse: Reuse,
    library: &'program Prepared,
    checked: &'program FindChecked<'program>,
}
