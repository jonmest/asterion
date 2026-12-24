//! What the steps make of the standard library alone.

use std::iter;

use asterion_check::Checked;
use asterion_core::Program;
use asterion_diag::{Diagnostics, Location};
use asterion_resolve::{EffectNames, ModuleScope};
use asterion_span::{FileId, ItemId, Symbol, SymbolTable, UnorderedSet};

use crate::code::scans::known;
use crate::compilation;
use crate::files::File;
use crate::project::checking::{self, CheckedCode, Known};
use crate::project::declarations::Resolution;
use crate::project::reuse;
use crate::project::{LookedAt, Project, Resolved};

/// The standard library after every step that does not depend on the program that uses it.
pub(crate) struct Prepared {
    pub(crate) prelude: File,
    /// The other modules.
    pub(crate) modules: Vec<File>,
    /// The names that each file declares and imports.
    pub(crate) scopes: Vec<ModuleScope>,
    pub(crate) resolution: Resolution,
    checked: CheckedCode,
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

impl Found {
    /// The same without what is about these files.
    pub(crate) fn without(&self, files: &UnorderedSet<FileId>) -> Self {
        Self {
            scopes: without(&self.scopes, files),
            resolve: without(&self.resolve, files),
            check: without(&self.check, files),
            lower: without(&self.lower, files),
        }
    }
}

/// The problems that are not in one of the files.
pub(crate) fn without(found: &[Diagnostics], files: &UnorderedSet<FileId>) -> Vec<Diagnostics> {
    let some = found.iter().filter(|found| !found.is_empty());
    let mut kept: Vec<Diagnostics> = some.cloned().collect();
    for found in &mut kept {
        found.retain(|report| {
            let file = match report.location() {
                Location::Text(span) => span.file,
                Location::Node(anchor) => anchor.item.file,
            };
            !files.contains(&file)
        });
    }
    kept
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
            looked_at: LookedAt::Program,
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

    /// Its declarations, in the order of the files, without those of the files `left_out`.
    pub(crate) fn declarations(&self, left_out: &UnorderedSet<FileId>) -> Vec<Resolved<'_>> {
        let files = iter::once(&self.prelude).chain(&self.modules);
        let prelude = self.scopes.first();
        let mut all = self
            .resolution
            .views(files, &self.scopes, prelude, self.prelude.id);
        all.retain(|declaration| !left_out.contains(&declaration.item.file));
        all
    }

    /// What the checker found out about a declaration, unless it is in one of the files `left_out`.
    pub(crate) fn checked(
        &self,
        item: ItemId,
        left_out: &UnorderedSet<FileId>,
    ) -> Option<&Checked> {
        let is_left_out = left_out.contains(&item.file);
        self.checked.get(&item).filter(|_| !is_left_out)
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
        let known = Known {
            program,
            signatures: &find,
            implementations: &checking::implementations(&declarations),
        };
        let checked = checking::check_code(known, &declarations, &mut found.check);
        let mut core = Program::default();
        // A library that is being changed can have errors.
        let steps = [&found.scopes, &found.resolve, &found.check];
        if !steps.iter().any(|found| checking::has_errors(found)) {
            found.lower = self
                .lower(known, &declarations, &|item| checked.get(&item), &mut core)
                .found;
        }
        if let Some(last) = declarations.last() {
            core.known = known::find(core.implementations.iter(), &known.context(last));
        }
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
