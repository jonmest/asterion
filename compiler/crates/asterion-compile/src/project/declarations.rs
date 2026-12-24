//! The names of each file, and its declarations with all names resolved.

use std::iter;

use asterion_diag::Diagnostics;
use asterion_resolve::{Body, EffectNames, ModuleScope, Names, Signature, SignatureKind};
use asterion_span::{FileId, ItemId};

use crate::files::File;
use crate::project::Project;

/// A declaration with all names resolved, as the steps after resolving see it.
#[derive(Clone, Copy)]
pub(crate) struct Resolved<'program> {
    pub(crate) item: ItemId,
    pub(crate) module: &'program str,
    /// The names of its module.
    pub(crate) own: &'program ModuleScope,
    pub(crate) prelude: Option<&'program ModuleScope>,
    pub(crate) signature: &'program Signature,
    pub(crate) body: Option<&'program Body>,
}

/// A declaration after resolving, which owns its signature and code.
pub(crate) struct Declared {
    item: ItemId,
    signature: Signature,
    body: Option<Body>,
}

/// The declarations of some files, in the order of the files.
pub(crate) struct Resolution {
    declared: Vec<Vec<Declared>>,
}

impl Resolution {
    /// The signatures of all declarations.
    pub(crate) fn signatures(&self) -> impl Iterator<Item = (ItemId, &Signature)> {
        let all = self.declared.iter().flatten();
        all.map(|declared| (declared.item, &declared.signature))
    }

    /// The signature of a declaration.
    pub(crate) fn signature(&self, item: ItemId) -> Option<&Signature> {
        let files = self.declared.iter();
        let mut file = files.filter(|declared| {
            declared
                .first()
                .is_some_and(|first| first.item.file == item.file)
        });
        let found =
            file.find_map(|declared| declared.iter().find(|declared| declared.item == item));
        found.map(|declared| &declared.signature)
    }

    /// Replaces each name for several effects by its effects (EFF-37).
    pub(crate) fn expand(&mut self, names: &EffectNames) {
        for declared in self.declared.iter_mut().flatten() {
            names.expand(&mut declared.signature);
            if let Some(body) = &mut declared.body {
                names.expand_body(body);
            }
        }
    }

    /// The declarations of `files`, which are the files that were resolved, with their names
    /// `scopes`. `prelude` are the names that the prelude gives to all files except to
    /// `prelude_file`, the prelude itself.
    pub(crate) fn views<'program>(
        &'program self,
        files: impl Iterator<Item = &'program File>,
        scopes: &'program [ModuleScope],
        prelude: Option<&'program ModuleScope>,
        prelude_file: FileId,
    ) -> Vec<Resolved<'program>> {
        let mut views = Vec::new();
        let all = files.zip(scopes).zip(&self.declared);
        for ((file, own), declared) in all {
            let prelude = prelude.filter(|_| file.id != prelude_file);
            views.extend(declared.iter().map(|declared| Resolved {
                item: declared.item,
                module: &file.module,
                own,
                prelude,
                signature: &declared.signature,
                body: declared.body.as_ref(),
            }));
        }
        views
    }

    /// Each declaration with code: its item, its body, and whether it is a test.
    pub(crate) fn bodies(&self) -> impl Iterator<Item = (ItemId, &Body, bool)> {
        let declared = self.declared.iter().flatten();
        declared.filter_map(|declared| {
            let body = declared.body.as_ref()?;
            let test = matches!(&declared.signature.kind, SignatureKind::Test);
            Some((declared.item, body, test))
        })
    }
}

impl<'program> Project<'program> {
    /// Resolves the declarations of `files`, whose names are `scopes`. `prelude` are the names of
    /// the prelude, unless the prelude is the first of the files. Returns the problems with them.
    pub(crate) fn resolve<'file, 'names>(
        &self,
        files: impl Iterator<Item = &'file File>,
        scopes: &'names [ModuleScope],
        prelude: Option<&'names ModuleScope>,
        program: asterion_resolve::Program<'names>,
    ) -> (Resolution, Vec<Diagnostics>) {
        let mut found = Vec::new();
        let mut declared = Vec::new();
        let prelude = prelude.or(scopes.first());
        for (file, own) in files.zip(scopes) {
            let prelude = prelude.filter(|_| file.id != self.prelude.id);
            let names = Names {
                program,
                own,
                prelude,
            };
            declared.push(declarations_of(file, &names, &mut found));
        }
        (Resolution { declared }, found)
    }

    /// The names that each file declares and imports, in the order of the files.
    pub(crate) fn scopes<'file>(
        &self,
        files: impl Iterator<Item = &'file File>,
        program: asterion_resolve::Program<'_>,
        found: &mut Vec<Diagnostics>,
    ) -> Vec<ModuleScope> {
        let mut scopes = Vec::new();
        for file in files {
            let (scope, problems) = asterion_resolve::module_scope(file.id, &program);
            found.push(problems);
            // The prelude imports names for all other modules.
            if file.id != self.prelude.id {
                let unused =
                    asterion_resolve::unused_imports(file.syntax(), &file.tree, &scope, &program);
                found.push(unused);
            }
            scopes.push(scope);
        }
        scopes
    }

    /// The files of the standard library, the prelude first.
    pub(crate) fn library_files(&self) -> impl Iterator<Item = &'program File> + Clone {
        iter::once(self.prelude).chain(self.library)
    }
}

/// Resolves the declarations of a file.
fn declarations_of(file: &File, names: &Names<'_>, found: &mut Vec<Diagnostics>) -> Vec<Declared> {
    let mut declared = Vec::new();
    for declaration in file.declarations() {
        let (signature, problems) =
            asterion_resolve::signature(declaration, names, file.syntax_error);
        let (body, more) = asterion_resolve::body(declaration, names, file.syntax_error);
        found.extend([problems, more]);
        declared.push(Declared {
            item: declaration.id,
            signature,
            body,
        });
    }
    declared
}
