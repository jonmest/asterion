//! What modules pass on with `pub import` (MOD-33, MOD-34).

use asterion_span::{FileId, ItemId, NodeId, Symbol, SymbolTable, UnorderedMap};
use asterion_spec::library::Known;

use crate::modules::checks::indexes;
use crate::modules::item_tree::{Item, ItemKind, ItemTree, Visibility};
use crate::modules::names::Program;
use crate::modules::packages::Modules;

/// The declarations of a file.
type FindTree<'program> = dyn Fn(FileId) -> &'program ItemTree + 'program;

/// How the declarations of a program are passed on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct PassedOn {
    /// What each index passes on, in the order of its text.
    by_index: UnorderedMap<FileId, Vec<Passed>>,
    /// The indexes that pass on a declaration. One that passes on what another one gives it comes
    /// after that one.
    ways: UnorderedMap<ItemId, Vec<Way>>,
    /// The index of each module that is a part of one (MOD-40).
    parts: UnorderedMap<FileId, FileId>,
}

/// A name that an index passes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Passed {
    pub(crate) item: ItemId,
    /// Who can import it from the index.
    visibility: Visibility,
}

/// An index that passes on a declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Way {
    pub(crate) index: FileId,
    /// The module that the index has it from.
    pub(crate) from: FileId,
    visibility: Visibility,
    /// The name in the import of the index.
    pub(crate) node: NodeId,
}

/// A name after `with` of an import that passes on names.
#[derive(Clone, Copy)]
struct Link {
    name: Symbol,
    way: Way,
}

/// A declaration as a module gives it to others: its own, or one that it passes on.
#[derive(Clone, Copy)]
pub struct Given<'program> {
    /// The declaration.
    pub item: &'program Item,
    /// The module.
    pub(crate) module: FileId,
    /// Who can import it from there.
    pub visibility: Visibility,
}

impl Given<'_> {
    /// Whether code in the file `from` can import it from the module.
    #[must_use]
    pub fn is_for(&self, from: FileId, modules: &Modules) -> bool {
        is_for(self.visibility, self.module, from, modules)
    }
}

/// Whether what the module `owner` gives to `visibility` is for the file `from` (MOD-11).
fn is_for(visibility: Visibility, owner: FileId, from: FileId, modules: &Modules) -> bool {
    match visibility {
        Visibility::Private => owner == from,
        Visibility::Package => modules.package_of(owner) == modules.package_of(from),
        Visibility::Public => true,
    }
}

/// Whether `part` comes with `whole`: a function of a trait, or what `deriving (Remote)` wrote for
/// an effect.
fn comes_with(part: &Item, whole: &Item, symbols: &SymbolTable) -> bool {
    if part.written_for == Some(whole.id) {
        return true;
    }
    let ItemKind::TraitFunction { .. } = part.kind else {
        return false;
    };
    let name = symbols.text(part.id.name);
    let owner = name.split_once('.').map(|(owner, _)| owner);
    whole.kind == ItemKind::Trait && owner == Some(&*symbols.text(whole.id.name))
}

impl Item {
    /// Whether code in the file `from` can use this declaration, from its own module or from an
    /// index that passes it on (MOD-10, MOD-11, MOD-33, PKG-06).
    #[must_use]
    pub fn visible_to(&self, from: FileId, modules: &Modules) -> bool {
        is_for(self.visibility, self.id.file, from, modules)
            || (modules.ways(self.id).iter())
                .any(|way| is_for(way.visibility, way.index, from, modules))
    }

    /// Who can use it, from its own module or from an index that passes it on (MOD-12).
    #[must_use]
    pub fn audience(&self, modules: &Modules) -> Visibility {
        let ways = modules.ways(self.id).iter();
        let widest = ways.map(|way| way.visibility).max();
        widest.map_or(self.visibility, |widest| widest.max(self.visibility))
    }
}

impl Modules {
    /// Notes what the modules pass on, once all of them are there.
    pub fn pass_on(&mut self, trees: &FindTree<'_>, symbols: &SymbolTable) {
        let links = self.links(trees);
        let mut found = PassedOn::default();
        // A name that goes through more indexes comes later.
        let mut steps: Vec<(usize, ItemId, Link)> = Vec::new();
        for link in &links {
            if let Some((count, item)) = source(*link, &links, trees) {
                // What is from another package keeps its place there, and this is reported.
                if self.package_of(link.way.from) == self.package_of(link.way.index) {
                    steps.push((count, item, *link));
                }
                found.by_index.or_default(link.way.index).push(Passed {
                    item,
                    visibility: link.way.visibility,
                });
            }
        }
        steps.sort_by_key(|(count, ..)| *count);
        let mut public = Vec::new();
        for (_, id, link) in steps {
            if link.way.visibility == Visibility::Public {
                public.push(id);
            }
            let tree = trees(id.file);
            let whole = tree.item(id);
            let parts = tree.items.iter();
            let parts = parts.filter(|part| {
                part.id == id || whole.is_some_and(|whole| comes_with(part, whole, symbols))
            });
            for part in parts {
                found.ways.or_default(part.id).push(link.way);
            }
        }
        for id in public {
            let ways = found.ways.get(&id).map_or(&[][..], Vec::as_slice);
            let Some(last) = ways.last() else { continue };
            for way in ways {
                let passed = found.by_index.get(&way.from).into_iter().flatten();
                let mut passed = passed.map(|passed| passed.visibility);
                if !passed.any(|visibility| visibility == Visibility::Public) {
                    found.parts.insert(way.from, last.index);
                }
            }
        }
        self.passed_on = found;
    }

    /// The names that imports pass on, sorted by the path of the index.
    fn links(&self, trees: &FindTree<'_>) -> Vec<Link> {
        let mut links = Vec::new();
        let prelude = self.prelude().into_iter();
        let files = self.iter().map(|(_, file)| file).chain(prelude);
        for index in files {
            let imports = trees(index).imports.iter();
            let passing = imports.filter(|import| import.passes_on());
            for import in passing {
                let Some(from) = self.find_from(index, &import.path) else {
                    continue;
                };
                links.extend(import.names.iter().map(|imported| Link {
                    name: imported.name,
                    way: Way {
                        index,
                        from,
                        visibility: import.visibility,
                        node: imported.node,
                    },
                }));
            }
        }
        links
    }

    /// The indexes that pass on a declaration, the last one last.
    pub(crate) fn ways(&self, item: ItemId) -> &[Way] {
        self.passed_on.ways.get(&item).map_or(&[], Vec::as_slice)
    }

    /// The modules that have a declaration: its own, and then the indexes that pass it on.
    pub fn homes(&self, item: ItemId) -> impl Iterator<Item = FileId> {
        let ways = self.ways(item).iter();
        [item.file].into_iter().chain(ways.map(|way| way.index))
    }

    /// The module that others import a declaration from (MOD-34).
    #[must_use]
    pub fn place_of(&self, item: ItemId) -> FileId {
        self.ways(item).last().map_or(item.file, |way| way.index)
    }

    /// Whether `item` is this declaration of the standard library, in the module that declares it or
    /// in the one that others import it from.
    #[must_use]
    pub fn is(&self, item: ItemId, known: Known, symbols: &SymbolTable) -> bool {
        let module = self.find(known.module);
        (module == Some(item.file) || module == Some(self.place_of(item)))
            && symbols.find(known.name) == Some(item.name)
    }

    /// The path that others import a declaration from, as messages show it (MOD-34).
    #[must_use]
    pub fn path_to(&self, item: ItemId) -> Option<String> {
        self.path_of(self.place_of(item))
    }

    /// The index that the module in `file` is a part of, if it is one (MOD-40).
    #[must_use]
    pub fn index_of(&self, file: FileId) -> Option<FileId> {
        self.passed_on.parts.get(&file).copied()
    }

    /// The parts of the index in `file`.
    pub(crate) fn parts_of(&self, index: FileId) -> impl Iterator<Item = FileId> {
        let files = self.iter().map(|(_, file)| file);
        files.filter(move |file| self.index_of(*file) == Some(index))
    }

    /// What the module in `file` passes on, in the order of its text.
    pub(crate) fn passed_by(&self, file: FileId) -> &[Passed] {
        let passed = self.passed_on.by_index.get(&file);
        passed.map_or(&[], Vec::as_slice)
    }
}

/// The declaration that a link leads to, and through how many indexes.
fn source(link: Link, links: &[Link], trees: &FindTree<'_>) -> Option<(usize, ItemId)> {
    let mut module = link.way.from;
    // Imports can lead in a circle, which is reported.
    for count in 0..=links.len() {
        let own = trees(module).named(link.name);
        if let Some(item) = own.filter(|item| item.has_own_name()) {
            let is_private = item.visibility == Visibility::Private;
            return (!is_private).then_some((count, item.id));
        }
        let mut others = links.iter();
        let next = others.find(|other| other.way.index == module && other.name == link.name)?;
        module = next.way.from;
    }
    None
}

impl<'program> Program<'program> {
    /// What the module in `file` has to give under `name`: its own declaration, or one that it
    /// passes on.
    #[must_use]
    pub fn given(&self, file: FileId, name: Symbol) -> Option<Given<'program>> {
        let own = (self.trees)(file).named(name);
        if let Some(item) = own.filter(|item| item.has_own_name()) {
            return Some(own_of(item));
        }
        if self.modules.is_left_out(file) {
            let mut passed = self.passed_by_left_out(file).into_iter();
            return passed.find(|given| given.item.id.name == name);
        }
        let mut passed = self.modules.passed_by(file).iter();
        self.given_by_index(file, passed.find(|passed| passed.item.name == name)?)
    }

    /// Everything that the module in `file` has to give: its own declarations and their parts, and
    /// then what it passes on, with the functions of traits.
    #[must_use]
    pub fn all_given(&self, file: FileId) -> Vec<Given<'program>> {
        let own = (self.trees)(file).items.iter().map(own_of);
        let mut given: Vec<_> = own.collect();
        for passed in self.passed_by(file) {
            let items = (self.trees)(passed.item.id.file).items.iter();
            let parts = items.filter(|part| {
                part.id == passed.item.id || comes_with(part, passed.item, self.symbols)
            });
            given.extend(parts.map(|item| Given { item, ..passed }));
        }
        given
    }

    /// The path that the file `from` imports a declaration by: from the last index that passes it on
    /// to `from`, unless that one needs `from` itself (MOD-34).
    #[must_use]
    pub fn import_path(&self, item: ItemId, from: FileId) -> Option<String> {
        let modules = self.modules;
        let homes = modules.homes(item).filter(|home| {
            let given = self.given(*home, item.name);
            let is_for = given.is_some_and(|given| given.is_for(from, modules));
            is_for && (*home == item.file || !indexes::leads_to(self, *home, from))
        });
        let home = homes.last().unwrap_or_else(|| modules.place_of(item));
        modules.path_from(from, home)
    }

    /// Whether other packages can import something from the module in `file` (MOD-34, MOD-40). Of a
    /// module that the program does not reach, only its text is looked at.
    #[must_use]
    pub fn has_something_for_others(&self, file: FileId) -> bool {
        if self.modules.is_left_out(file) {
            return (self.mentions)(file, "\npub ") && self.index_of_left_out(file).is_none();
        }
        if self.modules.index_of(file).is_some() {
            return false;
        }
        let own = (self.trees)(file).items.iter();
        let mut own = own.map(|item| item.visibility);
        let mut passed = self.modules.passed_by(file).iter();
        own.any(|visibility| visibility == Visibility::Public)
            || passed.any(|passed| passed.visibility == Visibility::Public)
    }

    /// The index that the module in `file` is a part of, also if the program does not reach it
    /// (MOD-40).
    pub(crate) fn index_of(&self, file: FileId) -> Option<FileId> {
        if self.modules.is_left_out(file) {
            return self.index_of_left_out(file);
        }
        self.modules.index_of(file)
    }

    /// The same for a module of the library that the program does not reach, found by the text of
    /// the others.
    fn index_of_left_out(&self, file: FileId) -> Option<FileId> {
        if (self.mentions)(file, "\npub import ") {
            return None;
        }
        let import = format!("\npub import {} ", self.modules.path_of_left_out(file)?);
        let mut others = self.modules.left_out();
        others.find(|other| (self.mentions)(*other, &import))
    }

    /// What the module in `file` passes on.
    fn passed_by(&self, file: FileId) -> Vec<Given<'program>> {
        if self.modules.is_left_out(file) {
            return self.passed_by_left_out(file);
        }
        let passed = self.modules.passed_by(file).iter();
        let passed = passed.filter_map(|passed| self.given_by_index(file, passed));
        passed.collect()
    }

    fn given_by_index(&self, index: FileId, passed: &Passed) -> Option<Given<'program>> {
        Some(Given {
            item: self.item(passed.item)?,
            module: index,
            visibility: passed.visibility,
        })
    }

    /// The same for a module of the library that the program does not reach, whose imports nobody
    /// followed.
    fn passed_by_left_out(&self, file: FileId) -> Vec<Given<'program>> {
        let mut given = Vec::new();
        let imports = (self.trees)(file).imports.iter();
        let passing = imports.filter(|import| import.passes_on());
        for import in passing {
            // The library has no circles, so this comes to an end.
            let Some(from) = self.modules.find_in_library(&import.path) else {
                continue;
            };
            let names = import.names.iter();
            given.extend(names.filter_map(|imported| {
                Some(Given {
                    module: file,
                    visibility: import.visibility,
                    ..self.given(from, imported.name)?
                })
            }));
        }
        given
    }
}

fn own_of(item: &Item) -> Given<'_> {
    Given {
        item,
        module: item.id.file,
        visibility: item.visibility,
    }
}
