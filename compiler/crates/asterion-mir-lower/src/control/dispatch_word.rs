//! Decision trees over word and tag keys: a switch when the keys are dense, and a balanced search
//! over sorted keys otherwise.

use asterion_core::Ty;
use asterion_mir::{Block, Compared, Comparison, LocalId, Statement, Value};

use crate::code::function::Lowering;
use crate::problem::{Lowered, Problem};

/// The keys of a word or tag decision tree.
pub(super) struct WordChoice<'targets> {
    /// The local that holds the word or tag.
    pub(super) subject: LocalId,
    /// How the values are compared.
    pub(super) compared: Compared,
    /// The type of the constants.
    pub(super) constant: Ty,
    /// The block that each arm does when its key fits.
    pub(super) targets: &'targets mut [Block],
    /// The largest valid tag, when the subject is the tag of a sum type.
    pub(super) last_tag: Option<u64>,
}

/// The largest key, counted from zero, for which a switch has no too many gaps.
pub(super) fn dense_limit(count: usize) -> u64 {
    let count = u64::try_from(count).unwrap_or(u64::MAX);
    count.saturating_mul(4).clamp(8, 64)
}

impl Lowering<'_, '_> {
    /// Emits a tree over word or tag keys, with a switch when the keys are dense.
    pub(super) fn emit_word_tree(
        &mut self,
        choice: &mut WordChoice<'_>,
        keys: &[(u64, usize)],
    ) -> Lowered<()> {
        // A `Bool` is only 0 or 1, so both keys cover every value and no fallback question is needed.
        if choice.constant == Ty::Bool
            && let [(0, false_arm), (1, true_arm)] = keys
        {
            let otherwise = take_target(choice.targets, *false_arm)?;
            let then = take_target(choice.targets, *true_arm)?;
            self.emit(Statement::If {
                condition: choice.subject,
                then,
                otherwise,
            });
            return Ok(());
        }
        let Some(&(max, _)) = keys.last() else {
            return Ok(());
        };
        if max <= dense_limit(keys.len()) {
            return self.emit_word_switch(choice, keys, max);
        }
        self.emit_word_search(choice, keys)
    }

    /// Emits a switch for keys from zero to `max`.
    fn emit_word_switch(
        &mut self,
        choice: &mut WordChoice<'_>,
        keys: &[(u64, usize)],
        max: u64,
    ) -> Lowered<()> {
        let size = usize::try_from(max).map_err(|_| Problem::Broken("a large key"))?;
        let all_tags = choice
            .last_tag
            .is_some_and(|last| last == max && size.saturating_add(1) == keys.len());
        let mut cases = Vec::with_capacity(size.saturating_add(1));
        let mut remaining = keys.iter().copied().peekable();
        for value in 0..=max {
            let found = remaining
                .peek()
                .copied()
                .filter(|(key, _)| *key == value)
                .map(|(_, arm)| arm);
            let block = match found {
                Some(arm) => {
                    remaining.next();
                    take_target(choice.targets, arm)?
                }
                None => Block::default(),
            };
            cases.push(block);
        }
        if !all_tags {
            cases.push(Block::default());
        }
        self.emit(Statement::Switch {
            value: choice.subject,
            cases,
        });
        Ok(())
    }

    /// Emits a balanced search tree over sorted word or tag keys.
    fn emit_word_search(
        &mut self,
        choice: &mut WordChoice<'_>,
        keys: &[(u64, usize)],
    ) -> Lowered<()> {
        let Some(&(bits, arm)) = keys.first() else {
            return Ok(());
        };
        if keys.len() == 1 {
            let expected = self.number(choice.constant.clone(), bits)?;
            let comparison = Value::Compare {
                operator: Comparison::Equal,
                compared: choice.compared,
                left: choice.subject,
                right: expected.local()?,
            };
            let fits = self.assign("fits", Ty::Bool, comparison)?;
            let target = take_target(choice.targets, arm)?;
            self.emit(Statement::If {
                condition: fits.local()?,
                then: target,
                otherwise: Block::default(),
            });
            return Ok(());
        }
        let split = keys.len().saturating_sub(1) / 2;
        let Some(&(pivot, _)) = keys.get(split) else {
            return Err(Problem::Broken("a word key outside its tree"));
        };
        let Some(left) = keys.get(..=split) else {
            return Err(Problem::Broken("a word key outside its tree"));
        };
        let Some(right) = keys.get(split.saturating_add(1)..) else {
            return Err(Problem::Broken("a word key outside its tree"));
        };
        let pivot_local = self.number(choice.constant.clone(), pivot)?;
        let comparison = Value::Compare {
            operator: Comparison::LessOrEqual,
            compared: choice.compared,
            left: choice.subject,
            right: pivot_local.local()?,
        };
        let fits = self.assign("fits", Ty::Bool, comparison)?;
        let (then, ()) = self.block(|this| this.emit_word_search(choice, left))?;
        let (otherwise, ()) = self.block(|this| this.emit_word_search(choice, right))?;
        self.emit(Statement::If {
            condition: fits.local()?,
            then,
            otherwise,
        });
        Ok(())
    }
}

/// Takes the block of an arm from the targets of a tree.
pub(super) fn take_target(targets: &[Block], arm: usize) -> Lowered<Block> {
    let target = targets
        .get(arm)
        .ok_or(Problem::Broken("a dispatch target outside the arms"))?;
    Ok(target.clone())
}
