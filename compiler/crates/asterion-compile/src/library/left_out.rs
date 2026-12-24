//! Modules of the standard library that a program does not reach.

use std::cell::OnceCell;

use asterion_resolve::ItemTree;
use asterion_span::{FileId, SymbolTable};
use asterion_syntax::ast::{AstNode, SourceFile};

/// A module that a program does not reach. Only messages name it, so nothing is done with it before
/// one of them asks what it declares.
#[derive(Clone)]
pub(crate) struct LeftOut {
    pub(crate) id: FileId,
    /// Its path, such as `std/system/files`.
    pub(crate) module: &'static str,
    text: &'static str,
    /// Its declarations, once a message asked for them.
    tree: OnceCell<ItemTree>,
}

impl LeftOut {
    pub(crate) fn new(id: FileId, module: &'static str, text: &'static str) -> Self {
        Self {
            id,
            module,
            text,
            tree: OnceCell::new(),
        }
    }

    /// Whether its text has these letters.
    pub(crate) fn mentions(&self, name: &str) -> bool {
        self.text.contains(name)
    }

    /// What it declares, with the names of `symbols`, which has to be the same table each time.
    pub(crate) fn tree(&self, symbols: &SymbolTable) -> Option<&ItemTree> {
        if self.tree.get().is_none() {
            let parsed = asterion_syntax::parse(self.text);
            let syntax = SourceFile::cast(parsed.syntax())?;
            let tree = asterion_resolve::item_tree(&syntax, self.id, symbols);
            self.tree.set(tree).ok()?;
        }
        self.tree.get()
    }
}
