//! Names for several traits after `deriving` (TYP-101). They stand for implementations of their parts, so
//! the declarations of a file are only complete when these names are resolved.

use asterion_diag::ErrorReported;
use asterion_span::{ItemId, TextRange, UnorderedMap};
use asterion_syntax::ast::{self, AstNode};

use crate::derive::signature::Derivable;
use crate::lowering::Lowering;
use crate::modules::names::Names;
use crate::source_map::{self, Declaration, Parent, Read};

/// What the names for several traits after `deriving` in a file stand for.
#[derive(Debug, Default)]
pub struct AfterDeriving {
    /// The traits, by the place of the name with what is in `( )` after it.
    traits: UnorderedMap<TextRange, Vec<ItemId>>,
}

impl AfterDeriving {
    /// Looks at the types among the declarations of a file. `None` if no such name is there.
    #[must_use]
    pub fn of(
        declarations: &[Declaration],
        names: &Names<'_>,
        syntax_error: Option<ErrorReported>,
    ) -> Option<Self> {
        let mut found = Self::default();
        for declaration in declarations {
            let ast::Item::TypeDecl(item) = &declaration.syntax else {
                continue;
            };
            // The implementations have the code of the type, and what `deriving (Remote)` wrote has no
            // such name.
            if declaration.parent != Parent::File || declaration.origin.is_some() {
                continue;
            }
            let derived = item.deriving().into_iter().flat_map(|list| list.traits());
            let mut unknown = derived
                .filter(|derived| !is_one_trait(derived, names))
                .peekable();
            if unknown.peek().is_none() {
                continue;
            }
            // The type has the messages about its traits.
            let mut lowering = Lowering::new(names, declaration, syntax_error, Read::WithoutCode);
            for derived in unknown {
                let of = derived.name();
                let of = of.and_then(|name| lowering.trait_after_deriving(&name).ok());
                if let Some(parts) = of.and_then(|of| names.program.trait_names.parts(of)) {
                    let parts = parts.iter().filter_map(|part| part.ok());
                    let place = derived.syntax().text_range();
                    found.traits.insert(place, parts.collect());
                }
            }
        }
        (!found.traits.is_empty()).then_some(found)
    }

    /// The traits that the name in `derived` stands for, if it is one for several.
    pub(crate) fn parts(&self, derived: &ast::DerivedTrait) -> Option<&[ItemId]> {
        let place = derived.syntax().text_range();
        self.traits.get(&place).map(Vec::as_slice)
    }
}

/// Whether a trait after `deriving` is surely no name for several: one that the compiler writes, in a
/// module that does not have something else with its name.
fn is_one_trait(derived: &ast::DerivedTrait, names: &Names<'_>) -> bool {
    let Some(name) = derived.name() else {
        return true;
    };
    let name = source_map::without_spaces(name.syntax());
    let symbol = names.program.symbols.intern(&name);
    Derivable::named(&name).is_some() && names.own.find(symbol).is_none()
}
