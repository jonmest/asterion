//! Translates a `Let` that gives a local its value.

use asterion_mir::{LocalId, Value as MirValue, ownership};
use cranelift_codegen::ir::InstBuilder;
use cranelift_codegen::ir::types::I64;

use super::translator::{Given, LastCall, Translator};
use crate::image::locations;
use crate::problem::Made;

impl Translator<'_, '_> {
    /// Translates the `Let` of `value` into `local`.
    pub(super) fn let_statement(&mut self, local: LocalId, value: &MirValue) -> Made<()> {
        self.panic_block = None;
        if ownership::gives_signal(value) {
            self.last_call = None;
        }
        self.current = Some(local);
        let location = self.location(local);
        self.locate(location);
        if let Some(slot) = (self.watch.as_mut()).and_then(|watch| watch.starts_line(location)) {
            let zero = self.builder.ins().iconst(I64, 0);
            self.builder.ins().stack_store(zero, slot, 0);
        }
        let deferred = self.defer_condition(local, value)?;
        let result = if deferred {
            None
        } else {
            Some(self.value(local, value))
        };
        self.current = None;
        if let Some(result) = result {
            // Its place in the frame is a part of the value: `let a = 1` may have no other code.
            let value = result?;
            self.set(local, value)?;
        }
        self.locate(locations::after(location));
        if let Some(block) = self.panic_block.take() {
            self.last_call = Some(LastCall {
                local,
                given: Given::Panicked(block),
            });
        }
        Ok(())
    }
}
