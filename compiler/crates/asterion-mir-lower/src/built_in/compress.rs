//! Lowers the functions of `std/encoding/compress`, which are all in the runtime library (PRG-73).

use asterion_abi::RuntimeFunction;
use asterion_core::{CompressOperation, Integer, Ty};
use asterion_mir::Value;

use crate::code::function::{Lowering, Valued};
use crate::problem::Lowered;

impl Lowering<'_, '_> {
    /// A function that makes bytes smaller or back, with its arguments.
    pub(super) fn compress(
        &mut self,
        operation: CompressOperation,
        values: &[Valued],
    ) -> Lowered<Valued> {
        let bytes = Ty::Array(Box::new(Ty::Integer(Integer::U8)));
        let (runtime, ty) = match operation {
            // The library has a type of its own for this object.
            CompressOperation::Start => (RuntimeFunction::CompressStart, bytes),
            CompressOperation::Add => (RuntimeFunction::CompressAdd, Ty::Bool),
            CompressOperation::Take => (RuntimeFunction::CompressTake, self.option_type(bytes)?),
            CompressOperation::Problem => (RuntimeFunction::CompressProblem, Ty::String),
            CompressOperation::Crc32 => (RuntimeFunction::CompressCrc32, Ty::Integer(Integer::U32)),
            CompressOperation::PackCached => (RuntimeFunction::CompressPackCached, bytes),
        };
        let locals = values
            .iter()
            .map(Valued::local)
            .collect::<Lowered<Vec<_>>>()?;
        self.assign("made", ty, Value::Runtime(runtime, locals))
    }
}
