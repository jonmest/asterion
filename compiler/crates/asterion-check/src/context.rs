//! What the checker can ask about the rest of the program.

use asterion_diag::Location;
use asterion_resolve::{
    Generic, ItemKind, Names, Program, Signature, SignatureKind, TypeDefinition,
};
use asterion_span::{Anchor, ItemId, NodeId, Symbol};

/// The rest of the program, as seen by the declaration that is checked.
#[derive(Clone, Copy)]
pub struct Context<'program> {
    /// The names that its module can use.
    pub names: Names<'program>,
    /// The signatures of all declarations. `None` if there is no such declaration.
    pub signatures: &'program dyn Fn(ItemId) -> Option<&'program Signature>,
}

/// The declaration of a type.
#[derive(Clone, Copy)]
pub(crate) struct Declared<'program> {
    pub(crate) generics: &'program [Generic],
    pub(crate) definition: &'program TypeDefinition,
    pub(crate) signature: &'program Signature,
}

impl<'program> Context<'program> {
    pub(crate) fn program(&self) -> Program<'program> {
        self.names.program
    }

    pub(crate) fn text(&self, symbol: Symbol) -> String {
        self.names.program.symbols.text(symbol)
    }

    pub(crate) fn declared(&self, item: ItemId) -> Option<Declared<'program>> {
        let signature = (self.signatures)(item)?;
        if let SignatureKind::Type(definition, _) = &signature.kind {
            Some(Declared {
                generics: &signature.generics,
                definition,
                signature,
            })
        } else {
            None
        }
    }

    /// The name of a declaration, for a label.
    pub(crate) fn name_of(&self, item: ItemId) -> Location {
        let found = self.names.program.item(item);
        let node = found.map_or(NodeId::ROOT, |found| found.name);
        Location::Node(Anchor { item, node })
    }

    /// Whether code in the file of `from` can see what the type `item` consists of (MOD-14).
    pub(crate) fn is_open(&self, item: ItemId, from: ItemId) -> bool {
        let found = self.names.program.item(item);
        found.is_some_and(|item| item.is_open_to(from.file))
    }

    pub(crate) fn is_sum(&self, item: ItemId) -> bool {
        let found = self.names.program.item(item).map(|item| &item.kind);
        matches!(
            found,
            Some(ItemKind::Type(asterion_resolve::TypeShape::Sum(_), _))
        )
    }

    /// Whether the module is the prelude, which may contain what is built into the compiler.
    pub(crate) fn is_prelude(&self) -> bool {
        self.names.prelude.is_none()
    }
}
