//! Lowers the functions of a call of gRPC, which are all in the runtime library (PRG-75).

use asterion_abi::RuntimeFunction;
use asterion_core::{GrpcOperation, Integer, Ty};

use crate::code::function::{Lowering, Valued};
use crate::problem::Lowered;

impl Lowering<'_, '_> {
    /// A function of a call of gRPC, with its arguments.
    pub(super) fn grpc(&mut self, operation: GrpcOperation, values: &[Valued]) -> Lowered<Valued> {
        // The library has types of its own for what comes and for headers.
        let object = || Ty::Array(Box::new(Ty::Integer(Integer::U8)));
        let (runtime, ty) = match operation {
            GrpcOperation::Receive => (RuntimeFunction::GrpcReceive, object()),
            GrpcOperation::Send => (RuntimeFunction::GrpcSend, Ty::Bool),
            GrpcOperation::Start => (RuntimeFunction::GrpcStart, Ty::Bool),
            GrpcOperation::End => (RuntimeFunction::GrpcEnd, Ty::Bool),
            GrpcOperation::Done => (RuntimeFunction::GrpcDone, Ty::Bool),
            GrpcOperation::Head => (RuntimeFunction::GrpcHead, object()),
            GrpcOperation::Left => (RuntimeFunction::GrpcLeft, Ty::Bool),
            GrpcOperation::Stop | GrpcOperation::Trail => {
                let locals = values.iter().map(|value| value.local).collect();
                let function = if operation == GrpcOperation::Stop {
                    RuntimeFunction::GrpcStop
                } else {
                    RuntimeFunction::GrpcTrail
                };
                return self.runtime_nothing(function, locals);
            }
        };
        let locals = values.iter().map(|value| value.local).collect();
        self.waits(runtime, locals, ty)
    }
}
