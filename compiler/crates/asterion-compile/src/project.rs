//! All files of a program together.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::iter;

use asterion_check::{Checked, ClauseTypes, Context, Implementations, Need};
use asterion_core::{Foreign, Function, Program, Test};
use asterion_diag::Diagnostics;
use asterion_resolve as resolve;
use asterion_resolve::{
    Body, EffectNames, Generic, Item, ItemKind, ItemTree, Layer, ModuleScope, Modules, Names,
    Offer, PackageId, Signature, SignatureKind,
};
use asterion_span::{FileId, ItemId, Symbol, SymbolTable, UnorderedMap};

use crate::code::lowering;
use crate::code::lowering::Code;
use crate::code::{traits, types, unsupported};
use crate::files::{Dependency, File, Origin, Used};
use crate::surface::{Surface, View};
use crate::trust::{self, Audit, Audited};
use crate::{clashes, start, unused};

/// The files of a program after parsing.
pub(crate) struct Project<'symbols> {
    pub(crate) symbols: &'symbols SymbolTable,
    pub(crate) prelude: File,
    /// The other modules of the standard library.
    pub(crate) library: Vec<File>,
    /// The files of the program itself, and of the packages that it needs.
    pub(crate) others: Vec<File>,
    pub(crate) packages: Vec<Link>,
}

/// What a package is called, and what it may import.
pub(crate) struct Link {
    pub(crate) package: PackageId,
    pub(crate) name: Option<String>,
    pub(crate) line: Option<String>,
    pub(crate) dependencies: Vec<Dependency>,
    pub(crate) layers: Vec<Layer>,
    pub(crate) offers: Vec<Offer>,
}

/// What a project without errors becomes.
pub(crate) struct Compiled {
    pub(crate) program: Program,
    pub(crate) surface: Surface,
    pub(crate) audit: Vec<Audited>,
    /// The system effects in the row of `main` (PRG-03).
    pub(crate) effects: Vec<String>,
}

/// A declaration with all names resolved.
pub(crate) struct Resolved<'program> {
    pub(crate) item: ItemId,
    module: &'program str,
    /// The names of its module.
    own: &'program ModuleScope,
    prelude: Option<&'program ModuleScope>,
    signature: Signature,
    pub(crate) body: Option<Body>,
}

/// What the checker found out about each declaration with code.
type CheckedCode = UnorderedMap<ItemId, Checked>;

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
    /// them is an error.
    pub(crate) fn compile(&self, found: &mut Vec<Diagnostics>) -> Option<Compiled> {
        let modules = self.modules();
        found.push(clashes::of(self));
        let tree = |file| &self.file(file).tree;
        let program = self.names(&modules, &tree);
        let scopes = self.scopes(program, found);
        let declarations = self.resolve(program, &scopes, found);
        found.push(unused::parameters(self, &declarations));
        let signatures = signatures(&declarations);
        let find = |item| signatures.get(&item).copied();
        let all = declarations.iter();
        let all = all.map(|declaration| (declaration.item, &declaration.signature));
        let known = Known {
            program: self.names(&modules, &tree),
            signatures: &find,
            implementations: &Implementations::new(all),
        };
        let checked = check_code(known, &declarations, found);
        check_together(known, &declarations, &checked, found);
        let context = known.context(declarations.last()?);
        let main = start::check(&context, found);
        if has_errors(found) {
            return None;
        }
        let named = RefCell::default();
        let view = View {
            project: self,
            named: &named,
            modules: &modules,
            signatures: &find,
        };
        let mut surface = Surface::default();
        for declaration in &declarations {
            view.add(declaration.item, &declaration.signature, &mut surface);
        }
        surface.dependencies = self.lines_of(&named.take());
        let all = declarations.iter();
        let all = all.map(|declaration| (declaration.item, &declaration.signature));
        let Audit { own, audit } = trust::audit(self, &modules, &context, all);
        surface.system_effects = own;
        let effects = main
            .as_ref()
            .map(|main| trust::of_main(self, &context, main.function()));
        let main = main.and_then(|main| start::lower(self, &main, &context, found));
        let mut program = self.lower(known, &declarations, &checked, found);
        program.main = main;
        program.async_effect = context.async_effect();
        program.waiting_effects = start::waiting_effects(&program, &context);
        (!has_errors(found)).then_some(Compiled {
            program,
            surface,
            audit,
            effects: effects.unwrap_or_default(),
        })
    }

    /// Which module is where, and which package may import which.
    pub(crate) fn modules(&self) -> Modules {
        let mut modules = Modules::default();
        for file in self.others.iter().chain(&self.library) {
            match file.origin {
                Origin::Source => modules.insert_into(file.package, file.module.clone(), file.id),
                Origin::Tests => {
                    modules.insert_test_into(file.package, file.module.clone(), file.id)
                }
            };
        }
        modules.add_to_library(self.prelude.id);
        for link in &self.packages {
            if let Some(name) = &link.name {
                modules.name(link.package, name.clone());
            }
            if !link.layers.is_empty() {
                modules.set_layers(link.package, link.layers.clone());
            }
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
        modules
    }

    pub(crate) fn into_files(self) -> impl Iterator<Item = File> {
        let library = iter::once(self.prelude).chain(self.library);
        library.chain(self.others)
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
    fn names<'program>(
        &'program self,
        modules: &'program Modules,
        trees: &'program dyn Fn(FileId) -> &'program ItemTree,
    ) -> asterion_resolve::Program<'program> {
        asterion_resolve::Program {
            symbols: self.symbols,
            modules,
            trees,
        }
    }

    fn files(&self) -> impl Iterator<Item = &File> {
        let library = iter::once(&self.prelude).chain(&self.library);
        library.chain(&self.others)
    }

    pub(crate) fn file(&self, id: FileId) -> &File {
        let mut files = self.others.iter().chain(&self.library);
        files.find(|file| file.id == id).unwrap_or(&self.prelude)
    }

    /// The names that each file declares and imports, in the order of the files.
    fn scopes(
        &self,
        program: asterion_resolve::Program<'_>,
        found: &mut Vec<Diagnostics>,
    ) -> Vec<ModuleScope> {
        found.push(asterion_resolve::import_cycles(&program));
        let mut scopes = Vec::new();
        for file in self.files() {
            let (scope, problems) = asterion_resolve::module_scope(file.id, &program);
            found.push(problems);
            // The prelude imports names for all other modules.
            if file.id != self.prelude.id {
                let unused = asterion_resolve::unused_imports(&file.syntax, &file.tree, &program);
                found.push(unused);
            }
            scopes.push(scope);
        }
        scopes
    }

    fn resolve<'program>(
        &'program self,
        program: asterion_resolve::Program<'program>,
        scopes: &'program [ModuleScope],
        found: &mut Vec<Diagnostics>,
    ) -> Vec<Resolved<'program>> {
        let mut declarations = Vec::new();
        for (file, own) in self.files().zip(scopes) {
            let prelude = scopes.first().filter(|_| file.id != self.prelude.id);
            let names = Names {
                program,
                own,
                prelude,
            };
            for declaration in &file.declarations {
                let (signature, problems) =
                    asterion_resolve::signature(declaration, &names, file.syntax_error);
                let (body, more) = asterion_resolve::body(declaration, &names, file.syntax_error);
                found.extend([problems, more]);
                declarations.push(Resolved {
                    item: declaration.id,
                    module: &file.module,
                    own,
                    prelude,
                    signature,
                    body,
                });
            }
        }
        // A name for several effects is replaced by its effects everywhere (EFF-37).
        let all = declarations.iter();
        let names =
            EffectNames::new(all.map(|declaration| (declaration.item, &declaration.signature)));
        for declaration in &mut declarations {
            names.expand(&mut declaration.signature);
            if let Some(body) = &mut declaration.body {
                names.expand_body(body);
            }
        }
        declarations
    }

    /// Turns all declarations into Core.
    fn lower<'program>(
        &self,
        known: Known<'program>,
        declarations: &'program [Resolved<'program>],
        checked: &CheckedCode,
        found: &mut Vec<Diagnostics>,
    ) -> Program {
        let mut program = Program::default();
        for declaration in declarations {
            let (id, signature) = (declaration.item, &declaration.signature);
            let context = known.context(declaration);
            if let SignatureKind::Trait(declared) = &signature.kind {
                match traits::declared(self, id, declared, &context) {
                    Ok(declared) => program.traits.push(declared),
                    Err(problems) => found.extend(problems),
                }
            }
            if let SignatureKind::Impl(_) = &signature.kind {
                match traits::implementation(self, id, signature, &context) {
                    Ok(implementation) => program.implementations.push(implementation),
                    Err(problems) => found.push(problems),
                }
            }
            program.foreign.extend(self.foreign(declaration, &context));
            let (Some(body), Some(checked)) = (&declaration.body, checked.get(&id)) else {
                continue;
            };
            let needs = asterion_check::needs(id, signature, &context);
            let clauses = asterion_check::needs_of_clauses(&checked.clause_types, &context);
            let all_needs: Vec<Need> = needs.iter().copied().chain(clauses).collect();
            let generics = self.with_clause_types(signature, &checked.clause_types);
            let code = Code {
                item: id,
                project: self,
                generics: &generics,
                context: &context,
                needs: &all_needs,
                body,
                checked,
            };
            let Some(body) = lower_code(code, found) else {
                continue;
            };
            self.add_code(declaration, &needs, body, &mut program);
        }
        program.with_ordered_values().with_arrays_changed_in_place()
    }

    /// The function of foreign code that this declares.
    fn foreign(&self, declaration: &Resolved<'_>, context: &Context<'_>) -> Option<Foreign> {
        let id = declaration.item;
        let SignatureKind::Function(function) = &declaration.signature.kind else {
            return None;
        };
        let kind = &self.item(id)?.kind;
        let ItemKind::ExternFunction(resolve::Foreign::JavaScript(Some(file))) = kind else {
            return None;
        };
        let file = file.strip_prefix("./").unwrap_or(file);
        let folder = declaration.module.rsplit_once('/');
        let text = |name| self.text(name);
        let shapes = asterion_check::shapes_of_foreign(id, &declaration.signature, context);
        // Without them, the declaration has a mistake, and the program is not built.
        let shapes = shapes
            .unwrap_or_else(|| asterion_check::ForeignShapes::unchecked(function.parameters.len()));
        let all = |shapes: &[asterion_check::Shape]| {
            let shapes = shapes.iter().map(|shape| types::shape(shape, &text));
            shapes.collect::<Vec<_>>()
        };
        let (parameters, defined) = (all(&shapes.parameters), all(&shapes.defined));
        let result = types::shape(&shapes.result, &text);
        let package = self.file(id.file).package;
        let mut packages = self.packages.iter();
        Some(Foreign {
            id,
            package: (packages.position(|link| link.package == package)).unwrap_or_default(),
            name: self.text(id.name),
            file: folder.map_or(file.to_owned(), |(folder, _)| format!("{folder}/{file}")),
            parameters,
            result,
            defined,
            waits: shapes.waits,
        })
    }

    /// A declaration's type parameters, and those of its clauses under new names: `T$2` (EFF-02).
    fn with_clause_types(&self, signature: &Signature, clauses: &[ClauseTypes]) -> Vec<Generic> {
        let mut generics = signature.generics.clone();
        for clause in clauses {
            for (position, generic) in (clause.first..).zip(&clause.generics) {
                let name = format!("{}${position}", self.text(generic.name));
                generics.push(Generic {
                    name: self.symbols.intern(&name),
                    ..generic.clone()
                });
            }
        }
        generics
    }

    /// Adds a function or test.
    fn add_code(
        &self,
        declaration: &Resolved<'_>,
        needs: &[Need],
        body: asterion_core::Body,
        program: &mut Program,
    ) {
        let (id, signature) = (declaration.item, &declaration.signature);
        let name = self.text(id.name);
        if signature.kind == SignatureKind::Test {
            // The tests of a dependency are not those of the program (PKG-06).
            if self.file(id.file).package != PackageId::PROGRAM {
                return;
            }
            program.tests.push(Test {
                module: declaration.module.to_owned(),
                name: test_name(&name).to_owned(),
                body,
            });
            return;
        }
        if let SignatureKind::Const(_) = signature.kind {
            program.values.push(id);
        }
        let generics = signature.generics.iter();
        program.functions.push(Function {
            id,
            name,
            type_parameters: generics.map(|generic| self.text(generic.name)).collect(),
            outer: signature.enclosing.map_or(0, |around| around.generics),
            needs: traits::needs(needs),
            body,
        });
    }
}

/// What the checker needs to know about the whole program.
#[derive(Clone, Copy)]
struct Known<'program> {
    program: asterion_resolve::Program<'program>,
    signatures: &'program dyn Fn(ItemId) -> Option<&'program Signature>,
    implementations: &'program Implementations,
}

impl<'program> Known<'program> {
    /// What the checker can ask while it looks at a declaration.
    fn context(&self, declaration: &Resolved<'program>) -> Context<'program> {
        Context {
            names: Names {
                program: self.program,
                own: declaration.own,
                prelude: declaration.prelude,
            },
            signatures: self.signatures,
            implementations: self.implementations,
        }
    }
}

/// Checks the types of each declaration.
fn check_code<'program>(
    known: Known<'program>,
    declarations: &'program [Resolved<'program>],
    found: &mut Vec<Diagnostics>,
) -> CheckedCode {
    let mut checked = CheckedCode::default();
    for declaration in declarations {
        let context = known.context(declaration);
        let (item, signature) = (declaration.item, &declaration.signature);
        found.push(asterion_check::check_signature(item, signature, &context));
        if let Some(body) = &declaration.body {
            let (code, problems) = asterion_check::check_body(item, signature, body, &context);
            found.push(problems);
            checked.insert(item, code);
        }
    }
    checked
}

/// Checks what can only be seen by looking at all declarations together.
fn check_together<'program>(
    known: Known<'program>,
    declarations: &'program [Resolved<'program>],
    checked: &'program CheckedCode,
    found: &mut Vec<Diagnostics>,
) {
    let Some(last) = declarations.last() else {
        return;
    };
    let context = known.context(last);
    let code = |item| checked.get(&item);
    let items = declarations.iter().map(|declaration| declaration.item);
    let items: Vec<_> = items.collect();
    found.push(asterion_check::endless_types(&items, &context, &code));
    found.push(asterion_check::circular_values(&items, &context, &code));
}

/// Turns the code of a function or test into Core, unless there is something that is not supported.
fn lower_code(code: Code<'_, '_>, found: &mut Vec<Diagnostics>) -> Option<asterion_core::Body> {
    let mut problems = unsupported::check(&code);
    let is_supported = problems.is_empty();
    let body = is_supported.then(|| lowering::body(code, &mut problems));
    found.push(problems);
    body?.ok()
}

fn signatures<'program>(
    declarations: &'program [Resolved<'_>],
) -> UnorderedMap<ItemId, &'program Signature> {
    let mut signatures = UnorderedMap::default();
    for declaration in declarations {
        signatures.insert(declaration.item, &declaration.signature);
    }
    signatures
}

fn has_errors(found: &[Diagnostics]) -> bool {
    found.iter().any(Diagnostics::has_errors)
}

/// The text between the quotes of `test "name"`, which identifies a test.
fn test_name(identity: &str) -> &str {
    let quoted = identity.strip_prefix("test ").unwrap_or(identity);
    let inside = quoted
        .strip_prefix('"')
        .and_then(|name| name.strip_suffix('"'));
    inside.unwrap_or(quoted)
}
