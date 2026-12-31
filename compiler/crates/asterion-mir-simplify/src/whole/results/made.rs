//! Makes an object of its words, where a caller needs one.

use asterion_mir::{Class, LocalId, Statement, Value};

use super::change::{Case, Change};
use super::layout::{Part, PartVariant, Slot, Word, Words};

impl Change<'_> {
    /// Gives a local a new object that has these words.
    pub(crate) fn make(&mut self, object: LocalId, part: &Part<'_>, words: &Words) {
        let variants = &part.layout.0;
        if let (1, Some((tag, variant))) = (variants.len(), variants.first_key_value()) {
            self.make_variant(object, *tag, &part.with(variant), words);
            return;
        }
        let Some(tag) = words.get(&Word::Tag(part.way.clone())).copied() else {
            return;
        };
        self.add(Statement::Declare(object));
        let mut cases = Vec::new();
        for (number, variant) in variants.iter().rev() {
            let code = self.apart(|this| {
                let made = this.beside(object, Class::Object);
                this.make_variant(made, *number, &part.with(variant), words);
                this.add(Statement::Set(object, made));
            });
            cases.push(Case { tag: *number, code });
        }
        self.by_variant(tag, cases);
    }

    fn make_variant(&mut self, object: LocalId, tag: u16, of: &PartVariant<'_>, words: &Words) {
        if let Some(empty) = of.variant.empty {
            self.add(Statement::Let(object, Value::Static(empty)));
            return;
        }
        let mut fields = Vec::new();
        for (way, slot) in of.slots() {
            match slot {
                Slot::Word(class) => fields.extend(words.get(&Word::Field(way, *class))),
                Slot::Inside(layout) => {
                    let made = self.beside(object, Class::Object);
                    self.make(made, &Part { layout, way }, words);
                    fields.push(made);
                }
            }
        }
        self.add(Statement::Let(object, Value::New { tag, fields }));
    }
}
