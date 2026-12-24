//! Everything that is wrong with the standard library, for whoever changes it.

use asterion_diag::{Diagnostics, Location};
use asterion_span::{FileId, UnorderedSet};

use crate::project::checking;
use crate::project::library::Prepared;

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

impl Found {
    /// The problems of all steps.
    pub(crate) fn all(&self) -> impl Iterator<Item = Diagnostics> {
        let steps = [&self.scopes, &self.resolve, &self.check, &self.lower];
        steps.into_iter().flatten().cloned()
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

impl Prepared {
    /// The problems with the names that its modules declare and import.
    pub(crate) fn found_in_names(&self) -> Found {
        Found {
            scopes: self.scope_problems.clone(),
            ..Found::default()
        }
    }

    /// What all steps find in all of it. A program only asks for the parts that it reaches.
    pub(crate) fn everything(&self) -> &Found {
        self.everything.get_or_init(|| {
            let mut found = self.found_in_names();
            found.scopes.extend(self.unused_imports());
            for resolved in &self.declarations(&UnorderedSet::default()) {
                let Some(written) = self.written(resolved.item) else {
                    continue;
                };
                found.check.push(self.check_signature(resolved));
                found.check.push(self.checked_of(written).problems.clone());
                let read = [
                    &self.signature_of(written).problems,
                    &self.body_of(written).problems,
                ];
                found.resolve.extend(read.into_iter().cloned());
            }
            let steps = [&found.scopes, &found.resolve, &found.check];
            // A library that is being changed can have errors, and code with a mistake has no Core.
            if !steps.iter().any(|found| checking::has_errors(found)) {
                for item in self.all_items() {
                    let code = self.written(item.id).map(|written| self.code_of(written));
                    let problems = code.into_iter().flat_map(|code| &code.lowering);
                    found.lower.extend(problems.cloned());
                }
            }
            found
        })
    }

    fn unused_imports(&self) -> Vec<Diagnostics> {
        self.ask(|asked| {
            // The prelude imports names for all other modules.
            let files = self.files.modules.iter().zip(self.scopes.iter().skip(1));
            let unused = files.map(|(file, scope)| {
                let program = &asked.known.program;
                asterion_resolve::unused_imports(file.syntax(), &file.tree, scope, program)
            });
            unused.collect()
        })
    }
}
