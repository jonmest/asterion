//! Names as small numbers, so that comparing them is cheap.

use crate::{Arena, Idx, UnorderedMap};

/// A name in a [`SymbolTable`].
///
/// Symbols have no order on purpose: their numbers depend on which file was read first. Sort by
/// the text instead (PAT-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Symbol(Idx<Box<str>>);

/// All names of a program. The compiler's database owns the only one and passes it along.
#[derive(Debug, Default)]
pub struct SymbolTable {
    texts: Arena<Box<str>>,
    symbols: UnorderedMap<Box<str>, Symbol>,
}

impl SymbolTable {
    /// The symbol for `text`. The same text always gives the same symbol.
    pub fn intern(&mut self, text: &str) -> Symbol {
        if let Some(&symbol) = self.symbols.get(text) {
            return symbol;
        }
        let symbol = Symbol(self.texts.alloc(text.into()));
        self.symbols.insert(text.into(), symbol);
        symbol
    }

    /// The text of a symbol from this table.
    pub fn text(&self, symbol: Symbol) -> &str {
        &self.texts[symbol.0]
    }
}

#[cfg(test)]
mod tests {
    use super::SymbolTable;

    #[test]
    fn equal_texts_share_a_symbol() {
        let mut table = SymbolTable::default();
        let order = table.intern("order");
        let customer = table.intern("customer");
        assert_eq!(table.intern("order"), order);
        assert_ne!(order, customer);
        assert_eq!(table.text(customer), "customer");
    }
}
