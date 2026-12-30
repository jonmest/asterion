//! The steps after parsing, from names to Core.

use asterion_check::Implementations;
use asterion_diag::Diagnostics;
use asterion_resolve::{EffectNames, ModuleScope, Modules, Names, TraitNames};
use asterion_span::{FileId, ItemId, UnorderedSet};

use crate::clashes;
use crate::files::File;
use crate::project::checking::{self, Known};
use crate::project::completion::Kept;
use crate::project::declarations::{self, Resolution};
use crate::project::index::{self, Index};
use crate::project::library::Found;
use crate::project::library::reuse::{self, Reuse};
use crate::project::program::{Compiled, Whole};
use crate::project::{LookedAt, Prepared, Project, Resolved};
use crate::warnings::unused;

/// The names in the code outside of the standard library.
struct OwnNames {
    files: UnorderedSet<FileId>,
    /// Which module is where.
    modules: Modules,
    /// The names that each of the files declares and imports.
    scopes: Vec<ModuleScope>,
    /// The names for several traits, with those of the standard library.
    trait_names: TraitNames,
    /// What was found in the standard library before.
    earlier: Found,
}

impl Project<'_> {
    /// Runs all steps after parsing. Adds problems to `found`, and returns the program if none of
    /// them is an error. What `library` found out about the standard library alone is used where
    /// the program cannot change it.
    /// With `index`, also fills it with what is at each place of the code.
    pub(crate) fn compile(
        &mut self,
        library: &Prepared,
        found: &mut Vec<Diagnostics>,
        index: Option<&mut Index>,
    ) -> Option<Compiled> {
        if let Some(clashes) = clashes::of_files(self) {
            found.push(clashes);
            return None;
        }
        let names = self.own_names(library, found);
        self.add_derived(library, &names);
        self.compile_named(library, names, found, index)
    }

    /// The steps after those that find the names of all files.
    fn compile_named(
        &self,
        library: &Prepared,
        names: OwnNames,
        found: &mut Vec<Diagnostics>,
        mut index: Option<&mut Index>,
    ) -> Option<Compiled> {
        let tree = |file| self.tree(file);
        let mentions = |file, name: &str| self.mentions(file, name);
        let program = self.names(&names.modules, &tree, &mentions, &names.trait_names);
        let resolution = self.resolve_own(library, &names.scopes, program, found);
        let prelude = library.scopes.first();
        let own = self.others.iter();
        let own = resolution.views(own, &names.scopes, prelude, library.prelude());
        let signatures = checking::signatures(&own);
        let find = |item: ItemId| {
            if names.files.contains(&item.file) {
                signatures.get(&item).copied()
            } else {
                library.signature(item)
            }
        };
        let known = Known {
            program,
            signatures: &find,
            implementations: &implementations(library, &names.files, &own),
        };
        let reuse = self.reuse(known, &own);
        let library_needed = self.looks_at_library(known, &own, reuse);
        let all = library_needed.then(|| library.declarations(&names.files));
        let declarations = [all.unwrap_or_default(), own.clone()].concat();
        found.push(unused::parameters(self, &declarations));
        let checked = match reuse {
            Reuse::Checked => checking::check_code(known, &own, found),
            Reuse::Again => checking::check_code(known, &declarations, found),
        };
        let compiled = {
            let in_library = |item| library.checked(item, &names.files);
            let checked_of = |item| checked.get(&item).or_else(|| in_library(item));
            if let Some(slot) = index.as_deref_mut() {
                *slot = index::build(self, known, &declarations, &checked_of);
            }
            let whole = Whole {
                known,
                modules: &names.modules,
                declarations: &declarations,
                own: &own,
                reuse,
                library,
                checked: &checked_of,
            };
            self.finish_all(&whole, &names.earlier, found)
        };
        if let Some(index) = index {
            let mut kept = Kept::new(names.modules, names.scopes, resolution);
            kept.trait_names = names.trait_names;
            kept.checked = checked;
            index.kept = Some(kept);
        }
        compiled
    }

    /// The steps after checking each declaration.
    fn finish_all(
        &self,
        whole: &Whole<'_>,
        earlier: &Found,
        found: &mut Vec<Diagnostics>,
    ) -> Option<Compiled> {
        if let LookedAt::Library(_) = self.looked_at {
            return self.finish_library(whole, earlier, found);
        }
        let compiled = self.finish(whole, found);
        if compiled.is_none() && !checking::has_errors(found) {
            // Only a library that somebody changes has mistakes that show nowhere else.
            found.extend(whole.library.everything().all());
        }
        compiled
    }

    /// Finds out which names the files outside of the standard library have.
    fn own_names(&self, library: &Prepared, found: &mut Vec<Diagnostics>) -> OwnNames {
        let files = self.own_files();
        let earlier = self.earlier(library, &files);
        let modules = self.modules();
        // Those of the program are not known yet, and no module or import depends on them.
        let known = library.trait_names.without(&files);
        let tree = |file| self.tree(file);
        let mentions = |file, name: &str| self.mentions(file, name);
        let program = self.names(&modules, &tree, &mentions, &known);
        let scopes = self.own_scopes(&earlier, program, found);
        found.extend(earlier.resolve.iter().chain(&earlier.check).cloned());
        let named = self.own_with_names(library, &scopes, program);
        let trait_names = declarations::trait_names(named, &known);
        OwnNames {
            files,
            modules,
            scopes,
            trait_names,
            earlier,
        }
    }

    /// Adds the implementations that the names for several traits after `deriving` stand for.
    fn add_derived(&mut self, library: &Prepared, names: &OwnNames) {
        let tree = |file| self.tree(file);
        let mentions = |file, name: &str| self.mentions(file, name);
        let program = self.names(&names.modules, &tree, &mentions, &names.trait_names);
        let own = self.own_with_names(library, &names.scopes, program);
        let several = declarations::after_deriving(own);
        for (file, several) in self.others.iter_mut().zip(several) {
            if let Some(several) = several {
                file.derive(&several, self.symbols);
            }
        }
    }

    /// The files outside of the standard library with the names that their code can use. `scopes` are
    /// those that they declare and import.
    fn own_with_names<'names>(
        &'names self,
        library: &'names Prepared,
        scopes: &'names [ModuleScope],
        program: asterion_resolve::Program<'names>,
    ) -> impl Iterator<Item = (&'names File, Names<'names>)> {
        let prelude = library.scopes.first();
        self.others.iter().zip(scopes).map(move |(file, own)| {
            let names = Names {
                program,
                own,
                prelude: prelude.filter(|_| file.id != self.library.prelude.id),
            };
            (file, names)
        })
    }

    /// What was found in the standard library before. A program only hears of the names of its modules
    /// here, and of the code that it reaches later.
    fn earlier(&self, library: &Prepared, own_files: &UnorderedSet<FileId>) -> Found {
        match self.looked_at {
            LookedAt::Program => library.found_in_names(),
            LookedAt::Library(_) => library.everything().without(own_files),
        }
    }

    /// Whether the steps that look at all declarations together need those of the standard library.
    fn looks_at_library(&self, known: Known<'_>, own: &[Resolved<'_>], reuse: Reuse) -> bool {
        matches!(self.looked_at, LookedAt::Library(_))
            || reuse == Reuse::Again
            || reuse::is_called_by_library(known, own)
    }

    /// Whether what the checker found out about the standard library holds with `own`.
    fn reuse(&self, known: Known<'_>, own: &[Resolved<'_>]) -> Reuse {
        match self.looked_at {
            LookedAt::Program => reuse::decide(known, own),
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
        Self::scopes(self.others.iter(), program, found)
    }

    /// Resolves the files outside of the standard library, whose names are `scopes`.
    fn resolve_own<'names>(
        &'names self,
        library: &'names Prepared,
        scopes: &'names [ModuleScope],
        program: asterion_resolve::Program<'names>,
        found: &mut Vec<Diagnostics>,
    ) -> Resolution {
        let own = self.own_with_names(library, scopes, program);
        let (mut resolution, problems) = self.resolve(own);
        found.extend(problems);
        // A name for several effects is replaced by its effects everywhere (EFF-37).
        let all = library.effect_names().chain(resolution.signatures());
        let names = EffectNames::new(all);
        resolution.expand(&names);
        resolution
    }
}

/// Which types have which traits, with those of the standard library first.
fn implementations(
    library: &Prepared,
    own_files: &UnorderedSet<FileId>,
    own: &[Resolved<'_>],
) -> Implementations {
    let headers = library.headers();
    let headers = headers.filter(|(item, _)| !own_files.contains(&item.file));
    let own = own.iter();
    let own = own.map(|declaration| (declaration.item, declaration.signature));
    Implementations::new(headers.chain(own))
}
