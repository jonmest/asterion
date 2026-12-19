//! Names as small numbers, so that comparing them is cheap.

use std::sync::{PoisonError, RwLock, RwLockReadGuard};

use crate::{Arena, ArenaIndex, UnorderedMap};

/// A name in a [`SymbolTable`].
///
/// Symbols have no order on purpose: their numbers depend on which file was read first. Sort by
/// the text instead (PAT-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Symbol(ArenaIndex<Box<str>>);

/// All names of a program. The compiler's database owns the only one and passes it along.
///
/// Names are added through a shared reference, because many queries need them. This is no hidden
/// state in the sense of STD-14: nothing can observe whether a name was already there.
#[derive(Debug, Default)]
pub struct SymbolTable {
    names: RwLock<Names>,
}

#[derive(Debug, Default, Clone)]
struct Names {
    texts: Arena<Box<str>>,
    symbols: UnorderedMap<Box<str>, Symbol>,
}

impl SymbolTable {
    /// The symbol for `text`. The same text always gives the same symbol.
    pub fn intern(&self, text: &str) -> Symbol {
        if let Some(symbol) = self.find(text) {
            return symbol;
        }
        let mut names = self.names.write().unwrap_or_else(PoisonError::into_inner);
        // Another thread may have added it in the meantime.
        if let Some(&symbol) = names.symbols.get(text) {
            return symbol;
        }
        let symbol = Symbol(names.texts.alloc(text.into()));
        names.symbols.insert(text.into(), symbol);
        symbol
    }

    /// The symbol for `text`, if that name occurs anywhere in the program.
    pub fn find(&self, text: &str) -> Option<Symbol> {
        self.read().symbols.get(text).copied()
    }

    /// The text of a symbol from this table.
    pub fn text(&self, symbol: Symbol) -> String {
        self.read().texts[symbol.0].to_string()
    }

    fn read(&self) -> RwLockReadGuard<'_, Names> {
        self.names.read().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A copy has the same symbols, and names added to one of them are not in the other. A table for
/// a program can so start from the names of a part that is shared, such as the standard library.
impl Clone for SymbolTable {
    fn clone(&self) -> Self {
        Self {
            names: RwLock::new(self.read().clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SymbolTable;

    #[test]
    fn equal_texts_share_a_symbol() {
        let table = SymbolTable::default();
        let order = table.intern("order");
        let customer = table.intern("customer");
        assert_eq!(table.intern("order"), order);
        assert_ne!(order, customer);
        assert_eq!(table.text(customer), "customer");
        assert_eq!(table.find("order"), Some(order));
        assert_eq!(table.find("invoice"), None);
    }

    // [PAT-03]
    #[test]
    fn a_copy_keeps_the_symbols_and_grows_alone() {
        let table = SymbolTable::default();
        let order = table.intern("order");
        let copy = table.clone();
        assert_eq!(copy.intern("order"), order);
        let invoice = copy.intern("invoice");
        assert_eq!(table.find("invoice"), None);
        assert_eq!(copy.text(invoice), "invoice");
    }
}
