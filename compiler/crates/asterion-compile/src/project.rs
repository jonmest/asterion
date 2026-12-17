//! All files of a program together.

use std::iter;

use asterion_check::{Checked, Context, Implementations};
use asterion_core::{Function, Program, Test};
use asterion_diag::Diagnostics;
use asterion_resolve::{
    Body, Item, ItemTree, ModuleScope, Modules, Names, Signature, SignatureKind,
};
use asterion_span::{FileId, ItemId, Symbol, SymbolTable, UnorderedMap};

use crate::code::lowering;
use crate::code::lowering::Code;
use crate::code::unsupported;
use crate::files::File;

/// The files of a program after parsing.
pub(crate) struct Project<'symbols> {
    pub(crate) symbols: &'symbols SymbolTable,
    pub(crate) prelude: File,
    /// The other modules of the standard library.
    pub(crate) library: Vec<File>,
    /// The files of the program itself.
    pub(crate) others: Vec<File>,
}

/// A declaration with all names resolved.
struct Resolved<'program> {
    item: ItemId,
    module: &'program str,
    /// The names of its module.
    own: &'program ModuleScope,
    prelude: Option<&'program ModuleScope>,
    signature: Signature,
    body: Option<Body>,
}

/// What the checker found out about each declaration with code.
type CheckedCode = UnorderedMap<ItemId, Checked>;

impl Project<'_> {
    /// Runs all steps after parsing. Adds problems to `found`, and returns the program if none of
    /// them is an error.
    pub(crate) fn compile(&self, found: &mut Vec<Diagnostics>) -> Option<Program> {
        let mut modules = Modules::default();
        // The standard library needs its own modules, so they replace others with the same path.
        for file in self.others.iter().chain(&self.library) {
            modules.insert(file.module.clone(), file.id);
        }
        for file in iter::once(&self.prelude).chain(&self.library) {
            modules.add_to_library(file.id);
        }
        let tree = |file| &self.file(file).tree;
        let program = self.names(&modules, &tree);
        let scopes = self.scopes(program, found);
        let declarations = self.resolve(program, &scopes, found);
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
        check_files(known, &declarations, &checked, found);
        let main = check_start(known, &declarations, found);
        if has_errors(found) {
            return None;
        }
        let program = Program {
            main,
            ..self.lower(&declarations, &checked, found)
        };
        (!has_errors(found)).then_some(program)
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

    fn file(&self, id: FileId) -> &File {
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
        let first_of_program = 1 + self.library.len();
        for (index, (file, own)) in self.files().zip(scopes).enumerate() {
            let prelude = scopes.first().filter(|_| index >= first_of_program);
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
        declarations
    }

    /// Turns all functions and tests into Core.
    fn lower(
        &self,
        declarations: &[Resolved<'_>],
        checked: &CheckedCode,
        found: &mut Vec<Diagnostics>,
    ) -> Program {
        let signatures = signatures(declarations);
        let mut program = Program::default();
        for declaration in declarations {
            let id = declaration.item;
            // The prelude has a trait that only the compiler uses.
            if declaration.prelude.is_some() {
                found.extend(unsupported::declaration(self, id, &declaration.signature));
            }
            // The functions of traits and implementations are not checked yet.
            if declaration.signature.enclosing.is_some() {
                continue;
            }
            let (Some(body), Some(checked)) = (&declaration.body, checked.get(&id)) else {
                continue;
            };
            let code = Code {
                item: id,
                project: self,
                signature: &declaration.signature,
                signatures: &signatures,
                body,
                checked,
            };
            let Some(body) = lower_code(code, found) else {
                continue;
            };
            let name = self.text(id.name);
            let generics = declaration.signature.generics.iter();
            if declaration.signature.kind == SignatureKind::Test {
                program.tests.push(Test {
                    module: declaration.module.to_owned(),
                    name: test_name(&name).to_owned(),
                    body,
                });
            } else {
                program.functions.push(Function {
                    id,
                    name,
                    type_parameters: generics.map(|generic| self.text(generic.name)).collect(),
                    body,
                });
            }
        }
        program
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

/// Checks what can only be seen by looking at all declarations of a file together.
fn check_files<'program>(
    known: Known<'program>,
    declarations: &'program [Resolved<'program>],
    checked: &'program CheckedCode,
    found: &mut Vec<Diagnostics>,
) {
    let code = |item| checked.get(&item);
    let of_same_file = |one: &Resolved<'_>, other: &Resolved<'_>| one.item.file == other.item.file;
    for declarations in declarations.chunk_by(of_same_file) {
        let Some(declaration) = declarations.first() else {
            continue;
        };
        let file = declaration.item.file;
        let context = known.context(declaration);
        found.push(asterion_check::endless_types(file, &context, &code));
        found.push(asterion_check::circular_values(file, &context, &code));
    }
}

/// Finds the function that the program starts with, and checks it.
fn check_start<'program>(
    known: Known<'program>,
    declarations: &'program [Resolved<'program>],
    found: &mut Vec<Diagnostics>,
) -> Option<ItemId> {
    let context = known.context(declarations.last()?);
    let main = asterion_check::main_function(&context)?;
    let signature = (known.signatures)(main)?;
    found.push(asterion_check::check_main(main, signature, &context));
    Some(main)
}

/// Turns the code of a function or test into Core, unless there is something that is not supported.
fn lower_code(code: Code<'_>, found: &mut Vec<Diagnostics>) -> Option<asterion_core::Body> {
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
