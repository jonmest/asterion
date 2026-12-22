//! What can be written at a place, for the completion of an editor: the names in scope, what can
//! follow a dot, and the variants in a pattern. An analysis keeps what the program declares for
//! it; the code before the place is known only through the [`Index`](crate::Index), so the place
//! is given as an offset in the text that was analyzed.

use std::cmp::Reverse;
use std::fmt;

use asterion_resolve::{
    Definition, Item, ItemKind, ItemTree, ModuleScope, Modules, Names, Primitive, Signature,
    Visibility,
};
use asterion_span::{FileId, ItemId, Symbol, SymbolTable, TextRange, TextSize};
use asterion_syntax::SyntaxKind;
use asterion_syntax::ast::AstNode;

use crate::compilation::Compilation;
use crate::files::File;
use crate::library::Library;
use crate::project::checking::CheckedCode;
use crate::project::declarations::Resolution;
use crate::project::index::Spot;
use crate::project::{Prepared, members, places};

/// Something that can be written at a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The name, as it is written.
    pub label: String,
    /// What it is.
    pub kind: CandidateKind,
    /// The declaration as it is written, or the type of a variable.
    pub detail: String,
    /// Its doc comment, without the `///`.
    pub doc: String,
}

/// What a [`Candidate`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateKind {
    /// A variable or parameter.
    Variable,
    /// A function.
    Function,
    /// A field of a record.
    Field,
    /// A variant of a sum type.
    Variant,
    /// An operation of an effect.
    Operation,
    /// A type.
    Type,
    /// A trait.
    Trait,
    /// An effect.
    Effect,
    /// A top-level `let`.
    Value,
    /// An imported module.
    Module,
}

/// What completion needs to know of the type of some code: the declaration or built-in type
/// whose module has its functions (EXP-39).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    Named(ItemId),
    Primitive(Primitive),
    Array,
}

/// What an analysis keeps of the program for completion. The standard library is in [`Library`].
pub(crate) struct Kept {
    pub(crate) modules: Modules,
    /// The names of each file of the program, in the order of `files`.
    pub(crate) scopes: Vec<ModuleScope>,
    pub(crate) resolution: Resolution,
    /// The files of the program and of its packages.
    pub(crate) files: Vec<File>,
    pub(crate) symbols: SymbolTable,
    /// What the checker found out about each declaration with code.
    pub(crate) checked: CheckedCode,
}

impl Kept {
    pub(crate) fn new(modules: Modules, scopes: Vec<ModuleScope>, resolution: Resolution) -> Self {
        Self {
            modules,
            scopes,
            resolution,
            files: Vec::new(),
            symbols: SymbolTable::default(),
            checked: CheckedCode::default(),
        }
    }
}

impl fmt::Debug for Kept {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Kept").finish_non_exhaustive()
    }
}

impl Compilation {
    /// What can follow a dot after the code that ends at `end` in `file`: the members of a module,
    /// the operations of an effect, the functions of a type, or the fields and functions of a
    /// value. `None` if the code before the dot is not known, as when it was not checked.
    #[must_use]
    pub fn members(
        &self,
        library: &Library,
        file: FileId,
        end: TextSize,
    ) -> Option<Vec<Candidate>> {
        let asked = Asked::new(self, library, file)?;
        if let Some(found) = members::of_name(&asked, end) {
            return Some(found);
        }
        let owner = asked.owner_ending_at(end)?;
        Some(members::of_value(&asked, owner))
    }

    /// The variants of the sum type of the code that ends at `end` in `file`, as for the patterns
    /// after `match value {`. `None` if its type is not a sum type that is known.
    #[must_use]
    pub fn variants(
        &self,
        library: &Library,
        file: FileId,
        end: TextSize,
    ) -> Option<Vec<Candidate>> {
        let asked = Asked::new(self, library, file)?;
        let Owner::Named(item) = asked.owner_ending_at(end)? else {
            return None;
        };
        let found = members::variants(&asked, item);
        (!found.is_empty()).then_some(found)
    }

    /// The modules that `import` can write with the prefix that is already there.
    #[must_use]
    pub fn import_paths(&self, library: &Library, file: FileId, prefix: &str) -> Vec<Candidate> {
        let Some(asked) = Asked::new(self, library, file) else {
            return Vec::new();
        };
        let paths = asked.kept.modules.importable_from(file);
        let paths: Vec<_> = paths.filter(|path| path.starts_with(prefix)).collect();
        paths
            .into_iter()
            .map(|path| {
                let label = path.strip_prefix(prefix).unwrap_or(&path).to_owned();
                Candidate {
                    label,
                    kind: CandidateKind::Module,
                    detail: format!("import {path}"),
                    doc: String::new(),
                }
            })
            .collect()
    }

    /// The names that `import path with` can bring into `file`.
    #[must_use]
    pub fn import_names(&self, library: &Library, file: FileId, path: &str) -> Vec<Candidate> {
        let Some(asked) = Asked::new(self, library, file) else {
            return Vec::new();
        };
        let Some(target) = asked.kept.modules.find_from(file, path) else {
            return Vec::new();
        };
        if target == file {
            return Vec::new();
        }
        let items = asked.tree(target).items.iter();
        let usable = items.filter(|item| {
            completion_has_name(item)
                && item.visible_to(file, &asked.kept.modules)
                && item.id.file != file
        });
        usable
            .filter_map(|item| {
                let kind = item_kind(&item.kind)?;
                asked.candidate(item.id, None, kind)
            })
            .collect()
    }

    /// The fields of the record literal or update at `offset`, if it is one.
    #[must_use]
    pub fn record_fields(
        &self,
        library: &Library,
        file: FileId,
        offset: TextSize,
    ) -> Option<Vec<Candidate>> {
        let asked = Asked::new(self, library, file)?;
        let mut owners: Vec<_> = asked
            .spots
            .iter()
            .filter(|spot| {
                spot.range.contains_inclusive(offset)
                    && spot
                        .owner
                        .is_some_and(|owner| matches!(owner, Owner::Named(_)))
            })
            .filter_map(|spot| match spot.owner? {
                Owner::Named(item) => Some((spot.range.len(), item)),
                Owner::Primitive(_) | Owner::Array => None,
            })
            .collect();
        owners.sort_by_key(|(len, _)| *len);
        for (_, item) in owners {
            let found = members::fields(&asked, item);
            if !found.is_empty() {
                return Some(found);
            }
        }
        None
    }

    /// The names that code at `offset` in `file` can use: its variables and parameters, the
    /// declarations and imports of its module, and the prelude. A later name hides an earlier one
    /// with the same text.
    #[must_use]
    pub fn names(&self, library: &Library, file: FileId, offset: TextSize) -> Vec<Candidate> {
        let Some(asked) = Asked::new(self, library, file) else {
            return Vec::new();
        };
        let mut found = Found::default();
        for local in asked.locals(offset) {
            found.add(local);
        }
        if let Some(scope) = asked.scope() {
            asked.scope_names(scope, Visibility::Private, &mut found);
        }
        if let Some(prelude) = asked.prepared.scopes.first() {
            asked.scope_names(prelude, Visibility::Package, &mut found);
        }
        found.all
    }
}

/// Candidates without two of the same name: the first one counts.
#[derive(Default)]
pub(crate) struct Found {
    pub(crate) all: Vec<Candidate>,
}

impl Found {
    pub(crate) fn add(&mut self, candidate: Candidate) {
        if !self.all.iter().any(|found| found.label == candidate.label) {
            self.all.push(candidate);
        }
    }
}

/// A question about a file of an analysis.
pub(crate) struct Asked<'analysis> {
    pub(crate) kept: &'analysis Kept,
    pub(crate) prepared: &'analysis Prepared,
    /// The file that asks.
    pub(crate) from: FileId,
    spots: &'analysis [Spot],
    /// Its text, as it was analyzed.
    pub(crate) text: &'analysis str,
}

impl<'analysis> Asked<'analysis> {
    pub(crate) fn new(
        compilation: &'analysis Compilation,
        library: &'analysis Library,
        from: FileId,
    ) -> Option<Self> {
        let kept = compilation.index.kept.as_ref()?;
        let spots = compilation
            .index
            .entries
            .get(&from)
            .map_or(&[][..], Vec::as_slice);
        let mut files = compilation.files.iter();
        let (_, file) = files.find(|(id, _)| *id == from)?;
        Some(Self {
            kept,
            prepared: library.prepared()?,
            from,
            spots,
            text: file.text(),
        })
    }

    /// The same question about another file, whose spots are not looked at.
    pub(crate) fn about(&self, from: FileId) -> Option<Self> {
        self.file(from)?;
        Some(Self {
            from,
            spots: &[],
            text: "",
            ..*self
        })
    }

    pub(crate) fn spots(&self) -> &'analysis [Spot] {
        self.spots
    }

    pub(crate) fn file(&self, id: FileId) -> Option<&'analysis File> {
        let library = self.prepared.modules.iter();
        let mut all = self.kept.files.iter().chain(library);
        let found = all.find(|file| file.id == id);
        found.or_else(|| (self.prepared.prelude.id == id).then_some(&self.prepared.prelude))
    }

    pub(crate) fn tree(&self, id: FileId) -> &'analysis ItemTree {
        self.file(id)
            .map_or(&self.prepared.prelude.tree, |file| &file.tree)
    }

    pub(crate) fn item(&self, id: ItemId) -> Option<&'analysis Item> {
        self.tree(id.file).item(id)
    }

    pub(crate) fn signature(&self, item: ItemId) -> Option<&'analysis Signature> {
        let own = self.kept.resolution.signature(item);
        own.or_else(|| self.prepared.resolution.signature(item))
    }

    /// The signatures of all declarations, those of the standard library first.
    pub(crate) fn signatures(&self) -> impl Iterator<Item = (ItemId, &'analysis Signature)> {
        let library = self.prepared.resolution.signatures();
        library.chain(self.kept.resolution.signatures())
    }

    pub(crate) fn text_of(&self, symbol: Symbol) -> String {
        self.kept.symbols.text(symbol)
    }

    /// The names of the file that asks.
    fn scope(&self) -> Option<&'analysis ModuleScope> {
        let position = |files: &[File]| files.iter().position(|file| file.id == self.from);
        if let Some(position) = position(&self.kept.files) {
            return self.kept.scopes.get(position);
        }
        // The prelude comes before the other modules of the library.
        let in_library = position(&self.prepared.modules)?;
        self.prepared.scopes.get(in_library + 1)
    }

    /// Runs `question` with the names that the file that asks can use.
    pub(crate) fn with_names<T>(&self, question: impl FnOnce(&Names<'_>) -> T) -> Option<T> {
        let trees = |file| self.tree(file);
        let names = Names {
            program: asterion_resolve::Program {
                symbols: &self.kept.symbols,
                modules: &self.kept.modules,
                trees: &trees,
            },
            own: self.scope()?,
            prelude: self.prepared.scopes.first(),
        };
        Some(question(&names))
    }

    /// The declaration `item`, or its part called `member`, as a candidate.
    pub(crate) fn candidate(
        &self,
        item: ItemId,
        member: Option<&str>,
        kind: CandidateKind,
    ) -> Option<Candidate> {
        let referred = places::referred(self.file(item.file)?, item, member)?;
        let label = member.map_or_else(|| self.text_of(item.name), str::to_owned);
        Some(Candidate {
            label,
            kind,
            detail: referred.header,
            doc: referred.doc,
        })
    }

    /// The spot of the longest code that ends at `end` and has a type that is known.
    pub(crate) fn owner_ending_at(&self, end: TextSize) -> Option<Owner> {
        let ending = self.spots.iter().filter(|spot| spot.range.end() == end);
        let known = ending.filter(|spot| spot.owner.is_some());
        let longest = known.max_by_key(|spot| spot.range.len())?;
        longest.owner
    }

    /// Whether a variable or parameter is written at `range`.
    pub(crate) fn is_variable(&self, range: TextRange) -> bool {
        let mut spots = self.spots.iter();
        spots.any(|spot| spot.range == range && spot.name.is_some())
    }

    /// The variables and parameters that code at `offset` can use, the latest first.
    fn locals(&self, offset: TextSize) -> Vec<Candidate> {
        let declared = self.spots.iter().filter(|spot| {
            let place = spot.referred.as_ref().and_then(|referred| referred.place);
            spot.name.is_some()
                && place.is_some_and(|place| place.file == self.from && place.range == spot.range)
                && spot.range.end() <= offset
                && self.reaches(spot.range, offset)
        });
        let mut declared: Vec<_> = declared.collect();
        declared.sort_by_key(|spot| Reverse(spot.range.start()));
        let candidates = declared.into_iter().map(|spot| Candidate {
            label: spot.name.clone().unwrap_or_default(),
            kind: CandidateKind::Variable,
            detail: spot.ty.clone().unwrap_or_default(),
            doc: String::new(),
        });
        candidates.collect()
    }

    /// Whether a variable declared at `declared` can be used at `offset`: the offset is inside the
    /// block, arm, closure, loop, or function that declares it.
    fn reaches(&self, declared: TextRange, offset: TextSize) -> bool {
        let Some(file) = self.file(self.from) else {
            return false;
        };
        let token = file.syntax.syntax().token_at_offset(declared.start());
        let Some(token) = token.right_biased() else {
            return false;
        };
        let scope = token.parent_ancestors().find(|node| {
            // The variables of a `let` can be used after it, but not in its value or its `else`.
            if node.kind() == SyntaxKind::LetStmt {
                return node.text_range().contains_inclusive(offset);
            }
            matches!(
                node.kind(),
                SyntaxKind::Block
                    | SyntaxKind::MatchArm
                    | SyntaxKind::ClosureExpr
                    | SyntaxKind::ForExpr
                    | SyntaxKind::WhileExpr
                    | SyntaxKind::IfExpr
                    | SyntaxKind::Clause
                    | SyntaxKind::Fn
                    | SyntaxKind::Test
            )
        });
        scope.is_some_and(|scope| {
            scope.kind() != SyntaxKind::LetStmt && scope.text_range().contains_inclusive(offset)
        })
    }

    /// The names of a module scope that are at least as visible as `least`, and the variants of
    /// its types.
    fn scope_names(&self, scope: &ModuleScope, least: Visibility, found: &mut Found) {
        for name in scope.names() {
            let Some(definition) = scope.find(*name) else {
                continue;
            };
            let label = self.text_of(*name);
            if let Definition::Module(file) = definition {
                if least == Visibility::Private {
                    let path = self.kept.modules.path_of(file).unwrap_or_default();
                    found.add(Candidate {
                        label,
                        kind: CandidateKind::Module,
                        detail: format!("import {path}"),
                        doc: String::new(),
                    });
                }
                continue;
            }
            let Some((item, kind)) = members::declared(definition) else {
                continue;
            };
            let visible = self.item(item).is_some_and(|item| item.visibility >= least);
            if !visible {
                continue;
            }
            if let Some(mut candidate) = self.candidate(item, None, kind) {
                candidate.label = label;
                found.add(candidate);
            }
            if kind == CandidateKind::Type {
                for variant in members::variants(self, item) {
                    found.add(variant);
                }
            }
        }
    }
}

/// Whether a declaration can be named on its own, not only through something else.
pub(crate) fn has_own_name(item: &Item) -> bool {
    if item.written_for.is_some() && item.kind == ItemKind::Function {
        return false;
    }
    match item.kind {
        ItemKind::Impl | ItemKind::TraitFunction | ItemKind::ImplFunction | ItemKind::Test => false,
        ItemKind::Function
        | ItemKind::ExternFunction(_)
        | ItemKind::Const
        | ItemKind::Type(..)
        | ItemKind::Trait
        | ItemKind::Effect(_)
        | ItemKind::EffectAlias => true,
    }
}

fn completion_has_name(item: &Item) -> bool {
    has_own_name(item)
}

fn item_kind(kind: &ItemKind) -> Option<CandidateKind> {
    match kind {
        ItemKind::Function | ItemKind::ExternFunction(_) => Some(CandidateKind::Function),
        ItemKind::Const => Some(CandidateKind::Value),
        ItemKind::Type(..) => Some(CandidateKind::Type),
        ItemKind::Trait => Some(CandidateKind::Trait),
        ItemKind::Effect(_) | ItemKind::EffectAlias => Some(CandidateKind::Effect),
        ItemKind::TraitFunction | ItemKind::ImplFunction | ItemKind::Impl | ItemKind::Test => None,
    }
}
