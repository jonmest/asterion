//! What the steps make of the standard library alone.
//!
//! A program needs little of it, so only the names of the modules are looked at when the library is
//! made. The signature of a declaration is read, and its code is checked and turned into Core, when
//! somebody asks for it. What comes out never depends on who asked, or on what was asked before.

use std::cell::OnceCell;

use std::sync::Arc;

use asterion_check::{Checked, Context, Implementations};
use asterion_core::{Function, Implementation, LibraryCode};
use asterion_diag::Diagnostics;
use asterion_resolve::{
    Body, Declaration, EffectNames, Item, ItemKind, ItemTree, ModuleScope, Modules, Names,
    Signature, TraitNames,
};
use asterion_span::{FileId, ItemId, SymbolTable, UnorderedMap, UnorderedSet};

use crate::compilation::{self, Wanted};
use crate::files::File;
use crate::project::checking::Known;
use crate::project::declarations;
use crate::project::library::LibraryFiles;
use crate::project::library::described::Described;
use crate::project::library::entry::{Entry, Place};
use crate::project::library::everything::Found;
use crate::project::{LookedAt, Project, Resolved};

/// The standard library after every step that does not depend on the program that uses it.
pub(crate) struct Prepared {
    pub(crate) symbols: Arc<SymbolTable>,
    /// The prelude, and then the other modules.
    pub(crate) files: LibraryFiles,
    /// Which module is where.
    modules: Modules,
    /// The names that each file declares and imports.
    pub(crate) scopes: Vec<ModuleScope>,
    /// The problems with those names.
    pub(crate) scope_problems: Vec<Diagnostics>,
    /// The names for several traits.
    pub(crate) trait_names: TraitNames,
    /// The declarations of each file.
    pub(super) entries: Vec<Vec<Entry>>,
    places: UnorderedMap<ItemId, Place>,
    pub(super) effect_names: EffectNames,
    pub(super) implementations: Implementations,
    pub(super) described: OnceCell<Described>,
    pub(super) everything: OnceCell<Found>,
}

/// A declaration of the library, with what the steps need to look at it.
#[derive(Clone, Copy)]
pub(super) struct Written<'library> {
    pub(super) declaration: &'library Declaration,
    pub(super) file: &'library File,
    pub(super) own: &'library ModuleScope,
    pub(super) prelude: Option<&'library ModuleScope>,
    pub(super) entry: &'library Entry,
}

impl<'library> Written<'library> {
    /// The declaration after resolving.
    pub(super) fn resolved(
        &self,
        signature: &'library Signature,
        body: Option<&'library Body>,
    ) -> Resolved<'library> {
        Resolved {
            item: self.declaration.id,
            module: &self.file.module,
            own: self.own,
            prelude: self.prelude,
            signature,
            body,
        }
    }
}

/// The library while a step looks at a declaration of it.
#[derive(Clone, Copy)]
pub(super) struct Asked<'program, 'library: 'program> {
    pub(super) library: &'library Prepared,
    /// The library as a program of its own.
    pub(super) project: &'program Project<'program>,
    pub(super) known: Known<'program>,
}

impl<'program, 'library: 'program> Asked<'program, 'library> {
    /// The names that the code of a declaration can use.
    pub(super) fn names(&self, written: Written<'library>) -> Names<'program> {
        Names {
            program: self.known.program,
            own: written.own,
            prelude: written.prelude,
        }
    }

    /// What the checker can ask while it looks at a declaration.
    pub(super) fn context(&self, resolved: &Resolved<'library>) -> Context<'program> {
        Context {
            names: Names {
                program: self.known.program,
                own: resolved.own,
                prelude: resolved.prelude,
            },
            signatures: self.known.signatures,
            implementations: self.known.implementations,
        }
    }
}

impl Prepared {
    /// Finds out which names the modules have, and which types have which traits.
    pub(crate) fn new(symbols: Arc<SymbolTable>, prelude: File, modules: Vec<File>) -> Self {
        let mut prepared = Self {
            symbols,
            files: LibraryFiles::new(prelude, modules),
            modules: Modules::default(),
            scopes: Vec::new(),
            scope_problems: Vec::new(),
            trait_names: TraitNames::default(),
            entries: Vec::new(),
            places: UnorderedMap::default(),
            effect_names: EffectNames::default(),
            implementations: Implementations::default(),
            described: OnceCell::new(),
            everything: OnceCell::new(),
        };
        prepared.modules = prepared.project().modules();
        let (scopes, problems) = prepared.read_scopes();
        prepared.scopes = scopes;
        prepared.scope_problems = problems;
        prepared.trait_names = prepared.ask(|asked| {
            let known = TraitNames::default();
            declarations::trait_names(asked.library.with_names(asked.known.program), &known)
        });
        prepared.add_derived();
        prepared.effect_names = prepared.read_effect_names();
        prepared.implementations = Implementations::new(prepared.headers());
        prepared
    }

    /// Adds the implementations that the names for several traits after `deriving` stand for. After that,
    /// all declarations are there.
    fn add_derived(&mut self) {
        let several = self.ask(|asked| {
            declarations::after_deriving(asked.library.with_names(asked.known.program))
        });
        for (file, several) in self.files.iter_mut().zip(several) {
            if let Some(several) = several {
                file.derive(&several, &self.symbols);
            }
        }
        for (file, content) in self.files.iter().enumerate() {
            let mut entries = Vec::new();
            for (position, declaration) in content.declarations().iter().enumerate() {
                self.places.insert(declaration.id, Place { file, position });
                entries.push(Entry::default());
            }
            self.entries.push(entries);
        }
    }

    /// Its files with the names that their code can use. The prelude, which is the first file, does not
    /// know its own names from outside.
    fn with_names<'names>(
        &'names self,
        program: asterion_resolve::Program<'names>,
    ) -> impl Iterator<Item = (&'names File, Names<'names>)> {
        let prelude = self.scopes.first();
        let files = self.files.iter().zip(&self.scopes).enumerate();
        files.map(move |(position, (file, own))| {
            let names = Names {
                program,
                own,
                prelude: prelude.filter(|_| position > 0),
            };
            (file, names)
        })
    }

    /// The library as a program of its own.
    fn project(&self) -> Project<'_> {
        Project {
            symbols: &self.symbols,
            library: &self.files,
            others: Vec::new(),
            packages: Vec::new(),
            packed: &compilation::no_files,
            left_out: &[],
            wanted: Wanted::Program,
            looked_at: LookedAt::Program,
        }
    }

    /// Answers a question about the library with what the steps know of all of it.
    pub(super) fn ask<'library, T>(
        &'library self,
        question: impl for<'program> FnOnce(Asked<'program, 'library>) -> T,
    ) -> T {
        let project = self.project();
        let tree = |file| self.tree(file);
        let mentions = |_, _: &str| true;
        let signatures = |item| self.signature(item);
        let known = Known {
            program: project.names(&self.modules, &tree, &mentions, &self.trait_names),
            signatures: &signatures,
            implementations: &self.implementations,
        };
        question(Asked {
            library: self,
            project: &project,
            known,
        })
    }

    /// The number of the prelude.
    pub(crate) fn prelude(&self) -> FileId {
        self.files.prelude.id
    }

    pub(super) fn tree(&self, file: FileId) -> &ItemTree {
        let file = self.files.find(file);
        &file.unwrap_or(&self.files.prelude).tree
    }

    /// The names that one of its files declares and imports.
    pub(crate) fn scope(&self, file: FileId) -> Option<&ModuleScope> {
        let mut scopes = self.files.iter().zip(&self.scopes);
        let (_, scope) = scopes.find(|(other, _)| other.id == file)?;
        Some(scope)
    }

    fn read_scopes(&self) -> (Vec<ModuleScope>, Vec<Diagnostics>) {
        self.ask(|asked| {
            let files = self.files.iter();
            let read = |file: &File| asterion_resolve::module_scope(file.id, &asked.known.program);
            files.map(read).unzip()
        })
    }

    /// The names for several effects, whose signatures are read here before anybody else does.
    fn read_effect_names(&self) -> EffectNames {
        let items = self.items(|kind| *kind == ItemKind::EffectAlias);
        let read = items.filter_map(|item| {
            let written = self.written(item.id)?;
            Some((item.id, self.read_signature(written).value))
        });
        let read: Vec<(ItemId, Signature)> = read.collect();
        EffectNames::new(read.iter().map(|(item, signature)| (*item, signature)))
    }

    /// Its declarations, in the order of the files.
    pub(super) fn all_items(&self) -> impl Iterator<Item = &Item> {
        self.files.iter().flat_map(|file| &file.tree.items)
    }

    /// Those of some kinds.
    pub(super) fn items(
        &self,
        is_wanted: impl Fn(&ItemKind) -> bool,
    ) -> impl Iterator<Item = &Item> {
        self.all_items().filter(move |item| is_wanted(&item.kind))
    }

    /// The signatures of its traits and implementations, in the order of the files.
    pub(crate) fn headers(&self) -> impl Iterator<Item = (ItemId, &Signature)> {
        let items = self.items(|kind| matches!(kind, ItemKind::Trait | ItemKind::Impl));
        items.filter_map(|item| Some((item.id, self.signature(item.id)?)))
    }

    /// The signatures of its names for several effects.
    pub(crate) fn effect_names(&self) -> impl Iterator<Item = (ItemId, &Signature)> {
        let items = self.items(|kind| *kind == ItemKind::EffectAlias);
        items.filter_map(|item| Some((item.id, self.signature(item.id)?)))
    }

    /// The signatures of all of its declarations, in the order of the files.
    pub(crate) fn signatures(&self) -> impl Iterator<Item = (ItemId, &Signature)> {
        let items = self.all_items();
        items.filter_map(|item| Some((item.id, self.signature(item.id)?)))
    }

    /// Its declarations with their code, in the order of the files, without those of the files
    /// `left_out`.
    pub(crate) fn declarations(&self, left_out: &UnorderedSet<FileId>) -> Vec<Resolved<'_>> {
        let items = self.all_items();
        let items = items.filter(|item| !left_out.contains(&item.id.file));
        items.filter_map(|item| self.resolved(item.id)).collect()
    }

    /// The first declaration, for whoever needs the names of the prelude and no declaration.
    pub(crate) fn first(&self) -> Option<Resolved<'_>> {
        self.resolved(self.all_items().next()?.id)
    }

    pub(super) fn written(&self, item: ItemId) -> Option<Written<'_>> {
        let Place { file, position } = *self.places.get(&item)?;
        let content = self.files.iter().nth(file)?;
        // The prelude, which is the first file, does not know its own names from outside. While the names are
        // read, there are none yet.
        let prelude = self.scopes.first().filter(|_| file > 0);
        Some(Written {
            declaration: content.declarations().get(position)?,
            file: content,
            own: self.scopes.get(file)?,
            prelude,
            entry: self.entries.get(file)?.get(position)?,
        })
    }

    /// The signature of a declaration.
    pub(crate) fn signature(&self, item: ItemId) -> Option<&Signature> {
        let written = self.written(item)?;
        Some(&self.signature_of(written).value)
    }

    /// A declaration with its code.
    pub(super) fn resolved(&self, item: ItemId) -> Option<Resolved<'_>> {
        let written = self.written(item)?;
        let signature = &self.signature_of(written).value;
        Some(written.resolved(signature, self.body_of(written).value.as_ref()))
    }

    /// What the checker found out about a declaration, unless it is in one of the files `left_out`.
    pub(crate) fn checked(
        &self,
        item: ItemId,
        left_out: &UnorderedSet<FileId>,
    ) -> Option<&Checked> {
        if left_out.contains(&item.file) {
            return None;
        }
        self.checked_of(self.written(item)?).value.as_ref()
    }

    /// The implementations of a trait, in Core.
    pub(crate) fn implementations_of(&self, of: ItemId) -> Vec<&Implementation> {
        let all = self.implementations.of(of).iter();
        all.filter_map(|item| self.implementation(*item)).collect()
    }
}

#[cfg(test)]
impl Prepared {
    /// How many of its functions were turned into Core, and how many it has.
    pub(crate) fn count(&self) -> (usize, usize) {
        let functions = self.items(|kind| {
            let is_own = matches!(kind, ItemKind::Function | ItemKind::ImplFunction);
            is_own || matches!(kind, ItemKind::TraitFunction { .. })
        });
        let functions = functions.filter_map(|item| self.written(item.id));
        let functions: Vec<_> = functions.collect();
        let looked_at = functions.iter().filter(|written| written.entry.has_code());
        (looked_at.count(), functions.len())
    }
}

/// The code of a function is checked and turned into Core when a program reaches it.
impl LibraryCode for Prepared {
    fn function(&self, id: ItemId) -> Option<&Function> {
        self.code_of(self.written(id)?).program.functions.first()
    }

    fn implementation(&self, id: ItemId) -> Option<&Implementation> {
        let program = &self.code_of(self.written(id)?).program;
        program.implementations.first()
    }
}
