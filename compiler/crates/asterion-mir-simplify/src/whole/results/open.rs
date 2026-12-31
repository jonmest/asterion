//! Finds the words of an object that a function gives back.

use asterion_mir::{Class, LocalId, Statement, Static, StaticField, StaticId, Value};

use super::change::{Case, Change};
use super::layout::{Part, PartVariant, Slot, Word, WordClass, Words};
use super::origins;

impl Change<'_> {
    /// The words of an object.
    pub(crate) fn open(&mut self, object: LocalId, part: &Part<'_>) -> Words {
        let known = self.open_known(object, part);
        let mut words = known.unwrap_or_else(|| self.open_unknown(object, part));
        for word in part.words() {
            let class = word.class();
            words
                .entry(word)
                .or_insert_with(|| self.nothing(object, class));
        }
        words
    }

    /// The words of an object that is a part of the program, was made right there, or comes from a call.
    fn open_known(&mut self, object: LocalId, part: &Part<'_>) -> Option<Words> {
        if let Some(given) = self.given.get(&object)
            && given.layout.as_ref() == Some(part.layout)
            && self.before.is_fixed(object)
        {
            let words = part.words().into_iter();
            return Some(words.zip(given.words.iter().copied()).collect());
        }
        let value = self.before.only_value(object)?;
        if let Value::New { tag, fields } = value {
            return self.open_new(object, *tag, fields, part);
        }
        if let Value::Static(id) = value {
            return self.open_static(object, *id, part);
        }
        None
    }

    fn open_new(
        &mut self,
        object: LocalId,
        tag: u16,
        fields: &[LocalId],
        part: &Part<'_>,
    ) -> Option<Words> {
        let variant = part.with(part.layout.0.get(&tag)?);
        let mut words = self.tag(object, tag, part);
        for (at, ((way, slot), field)) in variant.slots().into_iter().zip(fields).enumerate() {
            let class = self.before.local(*field).map(|local| local.class);
            let is_same = self.before.is_fixed(*field) && class == Some(self.slot_class(slot));
            let field = if is_same {
                *field
            } else {
                self.field(object, at, slot)
            };
            self.add_words(field, slot, way, &mut words);
        }
        Some(words)
    }

    fn open_static(&mut self, object: LocalId, id: StaticId, part: &Part<'_>) -> Option<Words> {
        let Static::Object { tag, fields, .. } = origins::static_object(self.shared.statics, id)?
        else {
            return None;
        };
        let variant = part.with(part.layout.0.get(tag)?);
        let mut words = self.tag(object, *tag, part);
        for ((way, slot), field) in variant.slots().into_iter().zip(fields) {
            let value = match field {
                StaticField::Number(number) => Value::Number(*number),
                StaticField::Static(id) => Value::Static(*id),
                StaticField::Code(_) => return None,
            };
            let field = self.define(object, self.slot_class(slot), value);
            self.add_words(field, slot, way, &mut words);
        }
        Some(words)
    }

    /// The word for a variant that is known, if there is one.
    fn tag(&mut self, like: LocalId, tag: u16, part: &Part<'_>) -> Words {
        let mut words = Words::new();
        if part.layout.0.len() > 1 {
            let tag = self.define(like, Class::Number, Value::Number(tag.into()));
            words.insert(Word::Tag(part.way.clone()), tag);
        }
        words
    }

    fn slot_class(&self, slot: &Slot) -> Class {
        match slot {
            Slot::Word(class) => self.class(*class),
            Slot::Inside(_) => Class::Object,
        }
    }

    /// Reads a field of an object.
    fn field(&mut self, object: LocalId, at: usize, slot: &Slot) -> LocalId {
        let at = u32::try_from(at).unwrap_or(u32::MAX);
        self.define(object, self.slot_class(slot), Value::Field(object, at))
    }

    /// Adds the words of a field that is in a local.
    fn add_words(&mut self, local: LocalId, slot: &Slot, way: Vec<u32>, words: &mut Words) {
        match slot {
            Slot::Word(class) => {
                words.insert(Word::Field(way, *class), local);
            }
            Slot::Inside(layout) => words.extend(self.open(local, &Part { layout, way })),
        }
    }

    /// The words of an object that can come from several places.
    fn open_unknown(&mut self, object: LocalId, part: &Part<'_>) -> Words {
        let variants = &part.layout.0;
        if let (1, Some((_, variant))) = (variants.len(), variants.first_key_value()) {
            return self.fields_of(object, &part.with(variant));
        }
        let tag = self.define(object, Class::Number, Value::Tag(object));
        let own = Word::Tag(part.way.clone());
        let mut words = Words::new();
        for word in part.words() {
            if word != own {
                let local = self.beside(object, self.class(word.class()));
                self.add(Statement::Declare(local));
                words.insert(word, local);
            }
        }
        let mut cases = Vec::new();
        for (number, variant) in variants.iter().rev() {
            let code = self.apart(|this| {
                let found = this.fields_of(object, &part.with(variant));
                for (word, local) in &words {
                    let value = found.get(word).copied();
                    let value = value.unwrap_or_else(|| this.nothing(object, word.class()));
                    this.add(Statement::Set(*local, value));
                }
            });
            cases.push(Case { tag: *number, code });
        }
        self.by_variant(tag, cases);
        words.insert(own, tag);
        words
    }

    fn fields_of(&mut self, object: LocalId, variant: &PartVariant<'_>) -> Words {
        let mut words = Words::new();
        for (at, (way, slot)) in variant.slots().into_iter().enumerate() {
            let field = self.field(object, at, slot);
            self.add_words(field, slot, way, &mut words);
        }
        words
    }

    /// What stands where a variant has no such field.
    fn nothing(&mut self, like: LocalId, class: WordClass) -> LocalId {
        let class = self.class(class);
        let nothing = if class == Class::Number {
            Value::Number(0)
        } else {
            Value::Static(self.shared.blank)
        };
        self.define(like, class, nothing)
    }
}
