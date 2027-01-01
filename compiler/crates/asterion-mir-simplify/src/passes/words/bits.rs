//! The words that reach each node, and the classes they settle.

use std::collections::BTreeMap;

use asterion_mir::{Class, Function, LocalId, Static, TypeBit};

use super::needed::{Needed, Node};
use super::origins::{Origin, Origins};

const NUMBER: u8 = 1;
const OBJECT: u8 = 2;
const CLOSING: u8 = 4;
const NULLABLE: u8 = 16;
const UNKNOWN: u8 = 8;

#[derive(Debug, Clone, Default)]
struct Word {
    unknown: bool,
    bits: Vec<u8>,
}

impl Word {
    fn merge(&mut self, other: &Self) -> bool {
        let before = (self.unknown, self.bits.clone());
        self.unknown |= other.unknown;
        if self.bits.len() < other.bits.len() {
            self.bits.resize(other.bits.len(), 0);
        }
        for (own, found) in self.bits.iter_mut().zip(&other.bits) {
            *own |= *found;
        }
        (self.unknown, &self.bits) != (before.0, &before.1)
    }

    fn add(&mut self, position: usize, flags: u8) -> bool {
        if self.bits.len() <= position {
            self.bits.resize(position + 1, 0);
        }
        let old = self.bits.get(position).copied().unwrap_or(0);
        if let Some(bit) = self.bits.get_mut(position) {
            *bit |= flags;
        }
        self.bits.get(position).copied().unwrap_or(0) != old
    }
}

/// Gives locals whose class depends on a word of type bits the class that every word says there.
pub(crate) fn refine(function: &mut Function, statics: &[Static]) -> bool {
    let needs_bits = function
        .locals
        .iter()
        .any(|local| matches!(local.class, Class::Unknown { .. }));
    if !needs_bits {
        return false;
    }
    let needed = Needed::of(function);
    let origins = Origins::of(function, &needed, statics);
    let words = Words::settle(&origins.of);
    let mut has_changed = false;
    for local in &mut function.locals {
        let Class::Unknown { types, bit } = local.class else {
            continue;
        };
        let Some(kind) = words.concrete(types, bit) else {
            continue;
        };
        let Some(class) = class_of(kind) else {
            continue;
        };
        local.class = class;
        has_changed = true;
    }
    has_changed
}

fn class_of(kind: u8) -> Option<Class> {
    if kind == NUMBER {
        return Some(Class::Number);
    }
    let objects = OBJECT | CLOSING | NULLABLE;
    (kind != 0 && kind & !objects == 0).then_some(Class::Object)
}

/// The words that reach each node.
struct Words {
    words: BTreeMap<Node, Word>,
}

impl Words {
    fn settle(origins: &BTreeMap<Node, Vec<Origin>>) -> Self {
        let mut words = Self {
            words: BTreeMap::new(),
        };
        for _ in 0..64 {
            if !words.round(origins) {
                break;
            }
        }
        for _ in 0..16 {
            if !words.close(origins) {
                break;
            }
            words.round(origins);
        }
        words
    }

    fn round(&mut self, origins: &BTreeMap<Node, Vec<Origin>>) -> bool {
        let mut changed = false;
        for (node, sources) in origins {
            let mut word = Word::default();
            for source in sources {
                self.read_origin(&mut word, source);
            }
            let found = self.words.entry(node.clone()).or_default();
            changed |= found.merge(&word);
        }
        changed
    }

    fn read_origin(&self, word: &mut Word, origin: &Origin) {
        match origin {
            Origin::Unknown => word.unknown = true,
            Origin::Node(source) => {
                if let Some(found) = self.words.get(source) {
                    word.merge(found);
                }
            }
            Origin::Bits(bits) => {
                for (position, bit) in bits.iter().enumerate() {
                    word.add(position, self.bit(*bit));
                }
            }
        }
    }

    fn bit(&self, bit: TypeBit) -> u8 {
        match bit {
            TypeBit::Number => NUMBER,
            TypeBit::Object => OBJECT,
            TypeBit::Closing => CLOSING,
            TypeBit::Nullable => NULLABLE,
            TypeBit::From { types, bit } => {
                let found = self.words.get(&Node::local(types));
                match found {
                    Some(word) if word.unknown => UNKNOWN,
                    Some(word) => usize::try_from(bit)
                        .ok()
                        .and_then(|bit| word.bits.get(bit).copied())
                        .unwrap_or(0),
                    None => 0,
                }
            }
        }
    }

    /// Marks bits that no word at all gave a value as unknown after the words stopped growing.
    fn close(&mut self, origins: &BTreeMap<Node, Vec<Origin>>) -> bool {
        let mut changed = false;
        for (node, sources) in origins {
            for source in sources {
                changed |= self.close_origin(node, source);
            }
        }
        changed
    }

    fn close_origin(&mut self, node: &Node, source: &Origin) -> bool {
        let Origin::Bits(bits) = source else {
            return false;
        };
        let mut changed = false;
        for (position, bit) in bits.iter().enumerate() {
            if matches!(bit, TypeBit::From { .. }) && self.bit(*bit) == 0 {
                let word = self.words.entry(node.clone()).or_default();
                changed |= word.add(position, UNKNOWN);
            }
        }
        changed
    }

    fn concrete(&self, types: LocalId, bit: u32) -> Option<u8> {
        let word = self.words.get(&Node::local(types))?;
        if word.unknown {
            return None;
        }
        let flags = word.bits.get(usize::try_from(bit).ok()?).copied()?;
        matches!(flags, NUMBER | OBJECT | CLOSING | NULLABLE).then_some(flags)
    }
}
