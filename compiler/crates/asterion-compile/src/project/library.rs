//! What the steps make of the standard library alone.

use std::iter;

use asterion_check::Implementations;
use asterion_core::Program;
use asterion_diag::Diagnostics;
use asterion_resolve::{EffectNames, ModuleScope};
use asterion_span::{Symbol, SymbolTable, UnorderedSet};

use crate::compilation;
use crate::files::File;
use crate::project::checking::{self, CheckedCode, Known};
use crate::project::declarations::Resolution;
use crate::project::reuse;
use crate::project::{Project, Resolved};

/// The standard library after every step that does not depend on the program that uses it.
pub(crate) struct Prepared {
    pub(crate) prelude: File,
    /// The other modules.
    pub(crate) modules: Vec<File>,
    /// The names that each file declares and imports.
    pub(crate) scopes: Vec<ModuleScope>,
    pub(crate) resolution: Resolution,
    pub(crate) checked: CheckedCode,
    /// Its Core, before the steps that look at the whole program.
    pub(crate) program: Program,
    pub(crate) found: Found,
    /// The names of the functions of its traits.
    pub(crate) trait_functions: UnorderedSet<Symbol>,
}

/// What each step found in the standard library.
#[derive(Default)]
pub(crate) struct Found {
    pub(crate) scopes: Vec<Diagnostics>,
    pub(crate) resolve: Vec<Diagnostics>,
    pub(crate) check: Vec<Diagnostics>,
    pub(crate) lower: Vec<Diagnostics>,
}

/// What the steps make of the files of the standard library.
struct Steps {
    scopes: Vec<ModuleScope>,
    resolution: Resolution,
    checked: CheckedCode,
    program: Program,
    found: Found,
    trait_functions: UnorderedSet<Symbol>,
}

impl Prepared {
    /// Resolves, checks, and lowers the parsed standard library.
    pub(crate) fn new(symbols: &SymbolTable, prelude: File, modules: Vec<File>) -> Self {
        let project = Project {
            symbols,
            prelude: &prelude,
            library: &modules,
            others: Vec::new(),
            packages: Vec::new(),
            packed: &compilation::no_files,
            left_out: Vec::new(),
            has_coverage: false,
        };
        let steps = project.prepare();
        Self {
            prelude,
            modules,
            scopes: steps.scopes,
            resolution: steps.resolution,
            checked: steps.checked,
            program: steps.program,
            found: steps.found,
            trait_functions: steps.trait_functions,
        }
    }

    /// Its declarations, in the order of the files.
    pub(crate) fn declarations(&self) -> Vec<Resolved<'_>> {
        let files = iter::once(&self.prelude).chain(&self.modules);
        let prelude = self.scopes.first();
        self.resolution
            .views(files, &self.scopes, prelude, self.prelude.id)
    }
}

impl Project<'_> {
    /// Runs the steps on the standard library, which is all that this project has.
    fn prepare(&self) -> Steps {
        let modules = self.modules();
        let tree = |file| self.tree(file);
        let mentions = |file, name: &str| self.mentions(file, name);
        let program = self.names(&modules, &tree, &mentions);
        let mut found = Found::default();
        let scopes = self.scopes(self.library_files(), program, &mut found.scopes);
        let (mut resolution, problems) = self.resolve(self.library_files(), &scopes, None, program);
        found.resolve = problems;
        resolution.expand(&EffectNames::new(resolution.signatures()));
        let files = self.library_files();
        let declarations = resolution.views(files, &scopes, scopes.first(), self.prelude.id);
        let signatures = checking::signatures(&declarations);
        let find = |item| signatures.get(&item).copied();
        let all = declarations.iter();
        let all = all.map(|declaration| (declaration.item, declaration.signature));
        let known = Known {
            program,
            signatures: &find,
            implementations: &Implementations::new(all),
        };
        let checked = checking::check_code(known, &declarations, &mut found.check);
        let mut core = Program::default();
        found.lower = self
            .lower(known, &declarations, &|item| checked.get(&item), &mut core)
            .found;
        let trait_functions = reuse::trait_functions(&declarations);
        Steps {
            scopes,
            resolution,
            checked,
            program: core,
            found,
            trait_functions,
        }
    }
}
