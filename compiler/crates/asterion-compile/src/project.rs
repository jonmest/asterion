//! All files of a program together.

use std::iter;

use asterion_check::{Checked, Context};
use asterion_diag::Diagnostics;
use asterion_resolve::{Body, ItemTree, ModuleScope, Modules, Names, Signature};
use asterion_span::{FileId, ItemId, SymbolTable, UnorderedMap};

use crate::files::File;

/// The files of a program after parsing.
pub(crate) struct Project<'symbols> {
    pub(crate) symbols: &'symbols SymbolTable,
    pub(crate) prelude: File,
    /// All files except the prelude.
    pub(crate) others: Vec<File>,
}

/// A declaration with all names resolved.
struct Resolved<'program> {
    item: ItemId,
    /// The names of its module.
    own: &'program ModuleScope,
    prelude: Option<&'program ModuleScope>,
    signature: Signature,
    body: Option<Body>,
}

/// What the checker found out about each declaration with code.
type CheckedCode = UnorderedMap<ItemId, Checked>;

impl Project<'_> {
    /// Runs all steps after parsing, and adds problems to `found`.
    pub(crate) fn check(&self, found: &mut Vec<Diagnostics>) {
        let mut modules = Modules::default();
        for file in &self.others {
            modules.insert(file.module.clone(), file.id);
        }
        let scopes = self.scopes(&modules, found);
        let declarations = self.resolve(&modules, &scopes, found);
        let checked = self.check_code(&modules, &declarations, found);
        self.check_files(&modules, &declarations, &checked, found);
    }

    pub(crate) fn into_files(self) -> impl Iterator<Item = File> {
        iter::once(self.prelude).chain(self.others)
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
        iter::once(&self.prelude).chain(&self.others)
    }

    fn file(&self, id: FileId) -> &File {
        let mut files = self.others.iter();
        files.find(|file| file.id == id).unwrap_or(&self.prelude)
    }

    /// The names that each file declares and imports, in the order of the files.
    fn scopes(&self, modules: &Modules, found: &mut Vec<Diagnostics>) -> Vec<ModuleScope> {
        let tree = |file| &self.file(file).tree;
        let program = self.names(modules, &tree);
        found.push(asterion_resolve::import_cycles(&program));
        let mut scopes = Vec::new();
        for file in self.files() {
            let (scope, problems) = asterion_resolve::module_scope(file.id, &program);
            let unused = asterion_resolve::unused_imports(&file.syntax, &file.tree, &program);
            found.extend([problems, unused]);
            scopes.push(scope);
        }
        scopes
    }

    fn resolve<'program>(
        &'program self,
        modules: &Modules,
        scopes: &'program [ModuleScope],
        found: &mut Vec<Diagnostics>,
    ) -> Vec<Resolved<'program>> {
        let tree = |file| &self.file(file).tree;
        let program = self.names(modules, &tree);
        let mut declarations = Vec::new();
        for (file, own) in self.files().zip(scopes) {
            let is_prelude = file.id == self.prelude.id;
            let prelude = scopes.first().filter(|_| !is_prelude);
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
                    own,
                    prelude,
                    signature,
                    body,
                });
            }
        }
        declarations
    }

    /// Checks the types of each declaration.
    fn check_code(
        &self,
        modules: &Modules,
        declarations: &[Resolved<'_>],
        found: &mut Vec<Diagnostics>,
    ) -> CheckedCode {
        let tree = |file| &self.file(file).tree;
        let program = self.names(modules, &tree);
        let signatures = signatures(declarations);
        let find = |item| signatures.get(&item).copied();
        let mut checked = CheckedCode::default();
        for declaration in declarations {
            let context = Context {
                names: declaration.names(program),
                signatures: &find,
            };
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

    /// Checks what can only be seen by looking at all declarations of a file together.
    fn check_files(
        &self,
        modules: &Modules,
        declarations: &[Resolved<'_>],
        checked: &CheckedCode,
        found: &mut Vec<Diagnostics>,
    ) {
        let tree = |file| &self.file(file).tree;
        let program = self.names(modules, &tree);
        let signatures = signatures(declarations);
        let signature = |item| signatures.get(&item).copied();
        let code = |item| checked.get(&item);
        let of_same_file =
            |one: &Resolved<'_>, other: &Resolved<'_>| one.item.file == other.item.file;
        for declarations in declarations.chunk_by(of_same_file) {
            let Some(declaration) = declarations.first() else {
                continue;
            };
            let file = declaration.item.file;
            let context = Context {
                names: declaration.names(program),
                signatures: &signature,
            };
            found.push(asterion_check::endless_types(file, &context, &code));
            found.push(asterion_check::circular_values(file, &context, &code));
        }
    }
}

impl Resolved<'_> {
    fn names<'program>(
        &'program self,
        program: asterion_resolve::Program<'program>,
    ) -> Names<'program> {
        Names {
            program,
            own: self.own,
            prelude: self.prelude,
        }
    }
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
