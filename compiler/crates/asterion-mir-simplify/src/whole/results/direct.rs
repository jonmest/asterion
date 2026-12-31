//! The results of calls that are only opened, so that nobody needs the object.
//!
//! A caller could always make the object again, and leave the rest to the pass that takes objects apart. But that pass
//! asks for the variant once more for each result. Here, whoever asks for the variant or for a field gets the word.

use std::collections::BTreeMap;

use asterion_mir::{Block, Class, LocalId, Statement, Value, blocks};

use super::layout::{Layout, Slot, Word, way_to};
use super::origins::Origins;
use crate::uses::Uses;

/// What a function reads of an object.
#[derive(Default)]
struct Reads {
    count: u32,
    fields: Vec<(u32, Class)>,
}

/// The objects of a function that it only opens, if they are what a call gives back.
pub(crate) struct Direct {
    reads: BTreeMap<LocalId, Reads>,
}

impl Direct {
    /// Finds the locals whose objects are only opened.
    pub(crate) fn of(origins: &Origins<'_>) -> Self {
        let mut reads: BTreeMap<LocalId, Reads> = BTreeMap::new();
        let mut left = vec![&origins.function.body];
        while let Some(Block(statements)) = left.pop() {
            for statement in statements {
                if let Statement::Let(_, Value::Tag(object)) = statement {
                    reads.entry(*object).or_default().count += 1;
                } else if let Statement::Let(local, Value::Field(object, field)) = statement
                    && let Some(local) = origins.local(*local)
                {
                    let reads = reads.entry(*object).or_default();
                    reads.count += 1;
                    reads.fields.push((*field, local.class));
                }
                left.extend(blocks::inner_blocks(statement));
            }
        }
        let uses = Uses::of(origins.function);
        reads.retain(|local, reads| {
            origins.is_fixed(*local) && uses.of_local(*local).reads == reads.count
        });
        Self { reads }
    }

    /// Whether everything that happens to an object with this list can be done with its words. `class` says what the class
    /// of a word is here.
    pub(crate) fn is_enough(
        &self,
        object: LocalId,
        layout: &Layout,
        class: &impl Fn(&Slot) -> Option<Class>,
    ) -> bool {
        self.reads.get(&object).is_some_and(|reads| {
            let mut fields = reads.fields.iter();
            fields.all(|(field, wanted)| slot_for(layout, *field, *wanted, class).is_some())
        })
    }
}

/// The one kind of field at a position whose values have a class. A field that a local without counts reads as an object
/// relies on the object around it, so nothing stands for that one.
pub(crate) fn slot_for<'layout>(
    layout: &'layout Layout,
    field: u32,
    wanted: Class,
    class: &impl Fn(&Slot) -> Option<Class>,
) -> Option<&'layout Slot> {
    let at = usize::try_from(field).ok()?;
    let slots = layout
        .0
        .values()
        .filter_map(|variant| variant.slots.get(at));
    let mut found: Vec<&Slot> = Vec::new();
    let slots = slots.filter(|slot| class(slot) == Some(wanted));
    for slot in slots {
        if !found.contains(&slot) {
            found.push(slot);
        }
    }
    match found.as_slice() {
        [slot] => Some(slot),
        _ => None,
    }
}

/// The words of a field, with the ways as the field itself says them.
pub(crate) fn words_of_field(
    words: &BTreeMap<Word, LocalId>,
    field: u32,
) -> BTreeMap<Word, LocalId> {
    let start = way_to(&[], usize::try_from(field).unwrap_or(usize::MAX));
    let inside = |way: &Vec<u32>| way.strip_prefix(start.as_slice()).map(<[u32]>::to_vec);
    let found = words.iter().filter_map(|(word, local)| {
        let word = match word {
            Word::Tag(way) => Word::Tag(inside(way)?),
            Word::Field(way, class) => Word::Field(inside(way)?, *class),
        };
        Some((word, *local))
    });
    found.collect()
}
