//! What an object consists of, as a list of words.
//!
//! The first word is the variant, if there is more than one. Then come the fields. Two variants share a word if they have a
//! field of the same class at the same position. An object inside of the object can be a list of words of its own.

use std::collections::BTreeMap;

use asterion_mir::{LocalId, StaticId};

/// Whether a word is an object, as a function and its callers both can say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum WordClass {
    /// Never.
    Number,
    /// Always.
    Object,
    /// If the bit is set in the word with types that the function gets as this parameter.
    Unknown { parameter: usize, bit: u32 },
}

/// A field of an object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Slot {
    /// It is one word.
    Word(WordClass),
    /// It is an object that is always made right there as well.
    Inside(Layout),
}

/// One variant of an object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Variant {
    pub(crate) slots: Vec<Slot>,
    /// The object of the program that stands for the variant, if it has no fields.
    pub(crate) empty: Option<StaticId>,
}

/// The variants that an object can have, by their positions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Layout(pub(crate) BTreeMap<u16, Variant>);

/// Where a field is in an object: the positions on the way through the objects around it.
pub(crate) type Way = Vec<u32>;

/// What a word of a list says.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Word {
    /// The variant of the object there.
    Tag(Way),
    /// The field there, with its class.
    Field(Way, WordClass),
}

impl Word {
    pub(crate) fn class(&self) -> WordClass {
        match self {
            Word::Tag(_) => WordClass::Number,
            Word::Field(_, class) => *class,
        }
    }
}

/// The words of one object, or of a part of one.
pub(crate) type Words = BTreeMap<Word, LocalId>;

/// An object at the end of a way: the whole one, or one inside of it.
pub(crate) struct Part<'layout> {
    pub(crate) layout: &'layout Layout,
    pub(crate) way: Way,
}

/// One variant of a part.
pub(crate) struct PartVariant<'layout> {
    pub(crate) variant: &'layout Variant,
    way: Way,
}

impl<'layout> Part<'layout> {
    pub(crate) fn whole(layout: &'layout Layout) -> Self {
        let way = Way::new();
        Self { layout, way }
    }

    pub(crate) fn with(&self, variant: &'layout Variant) -> PartVariant<'layout> {
        let way = self.way.clone();
        PartVariant { variant, way }
    }

    /// The words of the part, in their order.
    pub(crate) fn words(&self) -> Vec<Word> {
        let mut words = Vec::new();
        self.layout.add_words(&self.way, &mut words);
        words
    }
}

impl<'layout> PartVariant<'layout> {
    /// The fields, each with the way to it.
    pub(crate) fn slots(&self) -> Vec<(Way, &'layout Slot)> {
        let slots = self.variant.slots.iter().enumerate();
        slots
            .map(|(at, slot)| (way_to(&self.way, at), slot))
            .collect()
    }
}

/// The way to a field of the object at the end of another way.
pub(crate) fn way_to(way: &[u32], field: usize) -> Way {
    let mut way = way.to_vec();
    way.push(u32::try_from(field).unwrap_or(u32::MAX));
    way
}

impl Layout {
    /// The words of an object, in their order.
    pub(crate) fn words(&self) -> Vec<Word> {
        let mut words = Vec::new();
        self.add_words(&[], &mut words);
        words
    }

    fn add_words(&self, way: &[u32], words: &mut Vec<Word>) {
        let Layout(variants) = self;
        let add = |word: Word, words: &mut Vec<Word>| {
            if !words.contains(&word) {
                words.push(word);
            }
        };
        if variants.len() > 1 {
            add(Word::Tag(way.to_vec()), words);
        }
        for variant in variants.values() {
            for (field, slot) in variant.slots.iter().enumerate() {
                let way = way_to(way, field);
                match slot {
                    Slot::Word(class) => add(Word::Field(way, *class), words),
                    Slot::Inside(inside) => inside.add_words(&way, words),
                }
            }
        }
    }

    /// Whether some variant has a field. The others are objects of the program, which cost nothing.
    pub(crate) fn has_fields(&self) -> bool {
        let Layout(variants) = self;
        variants.values().any(|variant| !variant.slots.is_empty())
    }

    /// The same without lists for the objects inside.
    pub(crate) fn flat(&self) -> Layout {
        let Layout(variants) = self;
        let variants = variants.iter().map(|(tag, variant)| {
            let slots = variant.slots.iter().map(|slot| match slot {
                Slot::Word(class) => Slot::Word(*class),
                Slot::Inside(_) => Slot::Word(WordClass::Object),
            });
            let variant = Variant {
                slots: slots.collect(),
                empty: variant.empty,
            };
            (*tag, variant)
        });
        Layout(variants.collect())
    }

    /// What is right for objects of both kinds, if anything is.
    pub(crate) fn join(mut self, other: &Layout) -> Option<Layout> {
        for (tag, variant) in &other.0 {
            let joined = match self.0.remove(tag) {
                Some(own) => own.join(variant)?,
                None => variant.clone(),
            };
            self.0.insert(*tag, joined);
        }
        Some(self)
    }

    /// The same with other classes. `None` if one of them has none.
    pub(crate) fn with_classes(
        &self,
        change: &impl Fn(WordClass) -> Option<WordClass>,
    ) -> Option<Layout> {
        let mut variants = BTreeMap::new();
        for (tag, variant) in &self.0 {
            let slots = variant.slots.iter().map(|slot| {
                Some(match slot {
                    Slot::Word(class) => Slot::Word(change(*class)?),
                    Slot::Inside(inside) => Slot::Inside(inside.with_classes(change)?),
                })
            });
            let slots: Option<Vec<Slot>> = slots.collect();
            let empty = variant.empty;
            variants.insert(
                *tag,
                Variant {
                    slots: slots?,
                    empty,
                },
            );
        }
        Some(Layout(variants))
    }
}

impl Variant {
    fn join(self, other: &Variant) -> Option<Variant> {
        if self.slots.len() != other.slots.len() {
            return None;
        }
        let slots = self.slots.into_iter().zip(&other.slots);
        let slots: Option<Vec<Slot>> = slots.map(|(own, other)| own.join(other)).collect();
        Some(Variant {
            slots: slots?,
            empty: self.empty.or(other.empty),
        })
    }
}

impl Slot {
    fn join(self, other: &Slot) -> Option<Slot> {
        match (self, other) {
            (Slot::Inside(own), Slot::Inside(other)) => {
                // Two kinds of objects that do not fit each other are still objects.
                let joined = own.join(other).map(Slot::Inside);
                Some(joined.unwrap_or(Slot::Word(WordClass::Object)))
            }
            (Slot::Word(own), Slot::Word(other)) => (own == *other).then_some(Slot::Word(own)),
            (Slot::Word(WordClass::Object), Slot::Inside(_))
            | (Slot::Inside(_), Slot::Word(WordClass::Object)) => {
                Some(Slot::Word(WordClass::Object))
            }
            (Slot::Word(_), Slot::Inside(_)) | (Slot::Inside(_), Slot::Word(_)) => None,
        }
    }
}
