//! The labels of loops, by which `break` and `continue` find them.

use asterion_core::LoopId;
use asterion_mir::LabelId;
use asterion_span::UnorderedMap;

use crate::code::function::Lowering;

/// A block at the end of a loop, which a `continue` leaves.
pub(crate) struct ContinueBlock {
    of: LoopId,
    label: LabelId,
}

impl Lowering<'_, '_> {
    /// The labels of the Core loops so far, for `forget_loops_after`.
    pub(crate) fn loops(&self) -> UnorderedMap<usize, LabelId> {
        self.loops.clone()
    }

    /// Goes back to these labels, so that code which is lowered again gets others for its loops.
    pub(crate) fn forget_loops_after(&mut self, loops: UnorderedMap<usize, LabelId>) {
        self.loops = loops;
    }

    /// Whether a loop of this function has a label: whether it is in this function.
    pub(crate) fn has_loop(&self, id: LoopId) -> bool {
        self.loops.get(&id.0).is_some()
    }

    /// The label of a Core loop, which is new the first time.
    pub(crate) fn loop_label(&mut self, id: LoopId) -> LabelId {
        if let Some(label) = self.loops.get(&id.0) {
            return *label;
        }
        let label = self.label();
        self.loops.insert(id.0, label);
        label
    }

    /// Where a `continue` of the loop `id` goes, if a block stands at its end instead of the
    /// loop's header.
    pub(crate) fn continue_block(&self, id: LoopId) -> Option<LabelId> {
        self.continue_blocks
            .iter()
            .rev()
            .find(|block| block.of == id)
            .map(|block| block.label)
    }

    /// Makes `label` the block that a `continue` of the loop `id` leaves.
    pub(crate) fn push_continue_block(&mut self, id: LoopId, label: LabelId) {
        self.continue_blocks.push(ContinueBlock { of: id, label });
    }

    /// Ends the innermost block that a `continue` leaves.
    pub(crate) fn pop_continue_block(&mut self) {
        self.continue_blocks.pop();
    }
}
