//! Values that are written in the program, which a module makes once.

use std::fmt::Write as _;

use asterion_span::UnorderedMap;

/// Values that are written in the program, which the module makes once. Arrays get the mark that
/// lets their owner change them; records and variants without fields never change.
#[derive(Default)]
pub(crate) struct Constants {
    items: Vec<String>,
    index: UnorderedMap<String, usize>,
}

impl Constants {
    /// The name of a constant array with this JavaScript text.
    pub(crate) fn array(&mut self, code: String) -> String {
        let declaration = format!("$.array_constant({code})");
        self.intern(code, declaration)
    }

    /// The name of a constant value with this JavaScript text.
    pub(crate) fn value(&mut self, code: String) -> String {
        self.intern(code.clone(), code)
    }

    /// The name of the constant with this key and declaration, which is made once.
    fn intern(&mut self, key: String, declaration: String) -> String {
        if let Some(index) = self.index.get(&key) {
            return format!("$const{index}");
        }
        let index = self.items.len();
        self.index.insert(key, index);
        self.items.push(declaration);
        format!("$const{index}")
    }

    /// The declarations of all constants.
    pub(crate) fn declarations(&self) -> String {
        let mut text = String::new();
        for (index, declaration) in self.items.iter().enumerate() {
            writeln!(text, "const $const{index} = {declaration};").ok();
        }
        text
    }
}
