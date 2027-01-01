//! Decision trees over text keys: first the byte length, then the bytes where the keys differ,
//! and at a leaf the equality of the whole text.

use std::collections::BTreeMap;

use asterion_abi::RuntimeFunction;
use asterion_core::{Integer, Literal, Ty};
use asterion_mir::{Block, Compared, Comparison, LocalId, Statement, Value};

use crate::code::function::Lowering;
use crate::problem::{Lowered, Problem};

use super::dispatch::{MAX_TEXT_DEPTH, TextChoice, word_of};
use super::dispatch_word::{dense_limit, take_target};

/// A text key and the arm that it belongs to.
#[derive(Clone, Copy)]
pub(super) struct TextKey<'text> {
    /// The bytes of the key.
    pub(super) text: &'text str,
    /// The position of the arm.
    pub(super) arm: usize,
}

impl Lowering<'_, '_> {
    /// Emits the tree over text keys, first telling their byte lengths apart.
    pub(super) fn emit_text_choice(
        &mut self,
        choice: &mut TextChoice<'_>,
        keys: &[TextKey<'_>],
    ) -> Lowered<()> {
        let count = Ty::Integer(Integer::Usize);
        let length = self.assign("length", count, Value::Length(choice.subject))?;
        let length_local = length.local()?;
        let mut groups: BTreeMap<usize, Vec<TextKey<'_>>> = BTreeMap::new();
        for key in keys {
            groups.entry(key.text.len()).or_default().push(*key);
        }
        let entries: Vec<(usize, Vec<TextKey<'_>>)> = groups.into_iter().collect();
        self.emit_length_tree(choice, length_local, &entries)
    }

    /// Emits a switch when the lengths are dense, or a balanced search over them.
    fn emit_length_tree(
        &mut self,
        choice: &mut TextChoice<'_>,
        length_local: LocalId,
        entries: &[(usize, Vec<TextKey<'_>>)],
    ) -> Lowered<()> {
        let Some((max, _)) = entries.last() else {
            return Ok(());
        };
        let max = *max;
        if max <= usize::try_from(dense_limit(entries.len())).unwrap_or(usize::MAX) {
            return self.emit_length_switch(choice, length_local, entries, max);
        }
        self.emit_length_search(choice, length_local, entries)
    }

    /// Emits a switch over byte lengths from zero to `max`.
    fn emit_length_switch(
        &mut self,
        choice: &mut TextChoice<'_>,
        length_local: LocalId,
        entries: &[(usize, Vec<TextKey<'_>>)],
        max: usize,
    ) -> Lowered<()> {
        let mut cases = Vec::with_capacity(max.saturating_add(2));
        let mut remaining = entries.iter().peekable();
        for length in 0..=max {
            let found = remaining.peek().is_some_and(|(key, _)| *key == length);
            let block = if found {
                match remaining.next() {
                    Some((_, keys)) => self.group_block(choice, keys)?,
                    None => Block::default(),
                }
            } else {
                Block::default()
            };
            cases.push(block);
        }
        cases.push(Block::default());
        self.emit(Statement::Switch {
            value: length_local,
            cases,
        });
        Ok(())
    }

    /// Emits a balanced search over sorted byte lengths.
    fn emit_length_search(
        &mut self,
        choice: &mut TextChoice<'_>,
        length_local: LocalId,
        entries: &[(usize, Vec<TextKey<'_>>)],
    ) -> Lowered<()> {
        let Some((length, keys)) = entries.first() else {
            return Ok(());
        };
        if entries.len() == 1 {
            let expected = self.number(Ty::Integer(Integer::Usize), word_of(*length)?)?;
            let comparison = Value::Compare {
                operator: Comparison::Equal,
                compared: Compared::Number(asterion_abi::NumberType::Usize),
                left: length_local,
                right: expected.local()?,
            };
            let fits = self.assign("fits", Ty::Bool, comparison)?;
            let target = self.group_block(choice, keys)?;
            self.emit(Statement::If {
                condition: fits.local()?,
                then: target,
                otherwise: Block::default(),
            });
            return Ok(());
        }
        let split = entries.len().saturating_sub(1) / 2;
        let Some((pivot, _)) = entries.get(split) else {
            return Err(Problem::Broken("a byte length outside its tree"));
        };
        let Some(left) = entries.get(..=split) else {
            return Err(Problem::Broken("a byte length outside its tree"));
        };
        let Some(right) = entries.get(split.saturating_add(1)..) else {
            return Err(Problem::Broken("a byte length outside its tree"));
        };
        let pivot_local = self.number(Ty::Integer(Integer::Usize), word_of(*pivot)?)?;
        let comparison = Value::Compare {
            operator: Comparison::LessOrEqual,
            compared: Compared::Number(asterion_abi::NumberType::Usize),
            left: length_local,
            right: pivot_local.local()?,
        };
        let fits = self.assign("fits", Ty::Bool, comparison)?;
        let (then, ()) = self.block(|this| this.emit_length_search(choice, length_local, left))?;
        let (otherwise, ()) =
            self.block(|this| this.emit_length_search(choice, length_local, right))?;
        self.emit(Statement::If {
            condition: fits.local()?,
            then,
            otherwise,
        });
        Ok(())
    }

    /// A block that runs the tree of one length group.
    fn group_block(&mut self, choice: &mut TextChoice<'_>, keys: &[TextKey<'_>]) -> Lowered<Block> {
        let (block, ()) = self.block(|this| this.emit_text_group(choice, keys, 0))?;
        Ok(block)
    }

    /// Emits the tree over keys of one byte length.
    fn emit_text_group(
        &mut self,
        choice: &mut TextChoice<'_>,
        keys: &[TextKey<'_>],
        depth: usize,
    ) -> Lowered<()> {
        if keys.is_empty() {
            return Ok(());
        }
        if keys.len() == 1 || depth >= MAX_TEXT_DEPTH {
            return self.emit_text_equalities(choice, keys);
        }
        let Some(position) = common_prefix(keys) else {
            return self.emit_text_equalities(choice, keys);
        };
        let count = Ty::Integer(Integer::Usize);
        let offset = self.number(count, word_of(position)?)?;
        let byte = self.assign(
            "byte",
            Ty::Integer(Integer::U32),
            Value::Runtime(
                RuntimeFunction::TextUnit,
                vec![choice.subject, offset.local()?],
            ),
        )?;
        let byte_local = byte.local()?;
        let mut groups: BTreeMap<u8, Vec<TextKey<'_>>> = BTreeMap::new();
        for &key in keys {
            let Some(unit) = key.text.as_bytes().get(position).copied() else {
                return Err(Problem::Broken("a text key without its common byte"));
            };
            groups.entry(unit).or_default().push(key);
        }
        if groups.len() < 2 {
            return self.emit_text_equalities(choice, keys);
        }
        let groups: Vec<(u8, Vec<TextKey<'_>>)> = groups.into_iter().collect();
        self.emit_byte_tree(choice, byte_local, &groups, depth)
    }

    /// Emits a balanced search over the bytes that the keys of a group have.
    fn emit_byte_tree(
        &mut self,
        choice: &mut TextChoice<'_>,
        byte_local: LocalId,
        groups: &[(u8, Vec<TextKey<'_>>)],
        depth: usize,
    ) -> Lowered<()> {
        let Some((key, keys)) = groups.first() else {
            return Ok(());
        };
        if groups.len() == 1 {
            let expected = self.number(Ty::Integer(Integer::U8), u64::from(*key))?;
            let comparison = Value::Compare {
                operator: Comparison::Equal,
                compared: Compared::Word,
                left: byte_local,
                right: expected.local()?,
            };
            let fits = self.assign("fits", Ty::Bool, comparison)?;
            let (target, ()) =
                self.block(|this| this.emit_text_group(choice, keys, depth.saturating_add(1)))?;
            self.emit(Statement::If {
                condition: fits.local()?,
                then: target,
                otherwise: Block::default(),
            });
            return Ok(());
        }
        let split = groups.len().saturating_sub(1) / 2;
        let Some((pivot, _)) = groups.get(split) else {
            return Err(Problem::Broken("a byte outside its tree"));
        };
        let Some(left) = groups.get(..=split) else {
            return Err(Problem::Broken("a byte outside its tree"));
        };
        let Some(right) = groups.get(split.saturating_add(1)..) else {
            return Err(Problem::Broken("a byte outside its tree"));
        };
        let pivot_local = self.number(Ty::Integer(Integer::U8), u64::from(*pivot))?;
        let comparison = Value::Compare {
            operator: Comparison::LessOrEqual,
            compared: Compared::Word,
            left: byte_local,
            right: pivot_local.local()?,
        };
        let fits = self.assign("fits", Ty::Bool, comparison)?;
        let (then, ()) = self.block(|this| this.emit_byte_tree(choice, byte_local, left, depth))?;
        let (otherwise, ()) =
            self.block(|this| this.emit_byte_tree(choice, byte_local, right, depth))?;
        self.emit(Statement::If {
            condition: fits.local()?,
            then,
            otherwise,
        });
        Ok(())
    }

    /// Emits the equality of the whole text for each key.
    fn emit_text_equalities(
        &mut self,
        choice: &mut TextChoice<'_>,
        keys: &[TextKey<'_>],
    ) -> Lowered<()> {
        for key in keys {
            let literal = self.literal(&Literal::String(key.text.to_owned()))?;
            let comparison = Value::Compare {
                operator: Comparison::Equal,
                compared: Compared::Text,
                left: choice.subject,
                right: literal.local()?,
            };
            let fits = self.assign("fits", Ty::Bool, comparison)?;
            let target = take_target(choice.targets, key.arm)?;
            self.emit(Statement::If {
                condition: fits.local()?,
                then: target,
                otherwise: Block::default(),
            });
        }
        Ok(())
    }
}

/// The position of the first byte at which the keys of a group differ.
fn common_prefix(keys: &[TextKey<'_>]) -> Option<usize> {
    let first = keys.first()?.text.as_bytes();
    let same_length = keys.iter().all(|key| key.text.len() == first.len());
    if !same_length {
        return None;
    }
    let mut at = 0usize;
    while let Some(byte) = first.get(at) {
        let same = keys
            .iter()
            .all(|key| key.text.as_bytes().get(at) == Some(byte));
        if !same {
            break;
        }
        at = at.saturating_add(1);
    }
    (at < first.len()).then_some(at)
}
