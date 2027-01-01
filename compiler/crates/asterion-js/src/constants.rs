//! Arrays with elements that are written in the program, which a module makes once.

use std::fmt::Write as _;

use asterion_span::UnorderedMap;

/// Arrays with elements that are written in the program, which the module makes once.
#[derive(Default)]
pub(crate) struct Constants {
    items: Vec<String>,
    index: UnorderedMap<String, usize>,
}

impl Constants {
    /// The name of the constant with this JavaScript text, which is made once.
    pub(crate) fn intern(&mut self, code: String) -> String {
        if let Some(index) = self.index.get(&code) {
            return format!("$const{index}");
        }
        let index = self.items.len();
        self.index.insert(code.clone(), index);
        self.items.push(code);
        format!("$const{index}")
    }

    /// The declarations of all constants.
    pub(crate) fn declarations(&self) -> String {
        let mut text = String::new();
        for (index, code) in self.items.iter().enumerate() {
            writeln!(text, "const $const{index} = $.array_constant({code});").ok();
        }
        text
    }
}
