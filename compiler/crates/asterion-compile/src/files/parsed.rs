//! The code of a file after parsing, and where each part of it is.

use std::cell::OnceCell;
use std::fmt;
use std::rc::Rc;

use asterion_resolve::Declaration;
use asterion_span::{Anchor, ItemId, TextRange, UnorderedMap};
use asterion_syntax::ast::SourceFile;

/// The code of a file, and the places of its nodes. The places of a declaration are only looked up once
/// somebody asks for one of them, which hardly anybody does for the standard library. A copy is the
/// same code.
#[derive(Clone)]
pub(crate) struct Parsed {
    inside: Rc<Inside>,
}

struct Inside {
    syntax: SourceFile,
    declarations: Vec<Declaration>,
    /// Where each of them is in `declarations`.
    positions: UnorderedMap<ItemId, usize>,
    /// What stands for the imports, which belong to no declaration.
    imports: ItemId,
    places_of_imports: OnceCell<Vec<TextRange>>,
    /// The places of the nodes of each declaration, by their numbers.
    places: Vec<OnceCell<Vec<TextRange>>>,
}

impl Parsed {
    pub(crate) fn new(syntax: SourceFile, declarations: Vec<Declaration>, imports: ItemId) -> Self {
        let places = declarations.iter().map(|_| OnceCell::new());
        let places = places.collect();
        let mut positions = UnorderedMap::default();
        for (position, declaration) in declarations.iter().enumerate() {
            positions.insert(declaration.id, position);
        }
        Self {
            inside: Rc::new(Inside {
                syntax,
                declarations,
                positions,
                imports,
                places_of_imports: OnceCell::new(),
                places,
            }),
        }
    }

    pub(crate) fn syntax(&self) -> &SourceFile {
        &self.inside.syntax
    }

    /// The declarations of the file, in the order of the text.
    pub(crate) fn declarations(&self) -> &[Declaration] {
        &self.inside.declarations
    }

    /// Where a node is in the text that was parsed.
    pub(crate) fn find(&self, anchor: Anchor) -> Option<TextRange> {
        let places = self.places_in(anchor.item)?;
        places.get(anchor.node.position()).copied()
    }

    fn places_in(&self, item: ItemId) -> Option<&[TextRange]> {
        let inside = &*self.inside;
        if item == inside.imports {
            let places = &inside.places_of_imports;
            let read = || asterion_resolve::places_of_imports(&inside.syntax);
            return Some(places.get_or_init(read));
        }
        let position = *inside.positions.get(&item)?;
        let declaration = inside.declarations.get(position)?;
        let places = inside.places.get(position)?;
        Some(places.get_or_init(|| declaration.places()))
    }
}

/// The places of all nodes, so that two files can be compared.
impl fmt::Debug for Parsed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let declared = self.declarations().iter();
        let declared = declared.map(|declaration| declaration.id);
        let items = [self.inside.imports].into_iter().chain(declared);
        let places = items.map(|item| (item, self.places_in(item)));
        formatter.debug_map().entries(places).finish()
    }
}
