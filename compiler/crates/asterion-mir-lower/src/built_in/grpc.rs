//! Lowers the functions of a call of gRPC, which are all in the runtime library (PRG-75).

use asterion_abi::RuntimeFunction;
use asterion_core::{Effects, ExprId, GrpcOperation, Integer, Ty};
use asterion_mir::{Class, Statement, Value};

use crate::code::function::{Lowering, Valued};
use crate::problem::Lowered;

impl Lowering<'_, '_> {
    /// `grpc_call_handler(link, method, handler)`: the runtime library calls the closure, and gives
    /// back whether it ended without a panic, or its stop signal.
    pub(super) fn grpc_call_handler(
        &mut self,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        let mut locals = Vec::new();
        for argument in arguments {
            locals.push(self.expression(*argument)?.local()?);
        }
        locals.push(self.handlers_or_zero(effects)?);
        let ended = self.local("ended", Class::Number)?;
        let call = Value::Runtime(RuntimeFunction::GrpcCallHandler, locals);
        self.emit(Statement::Let(ended, call));
        self.check_stop_of(effects)?;
        Ok(Valued::one(ended, Ty::Bool))
    }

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
            GrpcOperation::Panic => {
                let locals = values
                    .iter()
                    .map(Valued::local)
                    .collect::<Lowered<Vec<_>>>()?;
                return self.assign(
                    "panic",
                    object(),
                    Value::Runtime(RuntimeFunction::GrpcPanic, locals),
                );
            }
            GrpcOperation::Stop | GrpcOperation::Trail => {
                let locals = values
                    .iter()
                    .map(Valued::local)
                    .collect::<Lowered<Vec<_>>>()?;
                let function = if operation == GrpcOperation::Stop {
                    RuntimeFunction::GrpcStop
                } else {
                    RuntimeFunction::GrpcTrail
                };
                return self.runtime_nothing(function, locals);
            }
        };
        let locals = values
            .iter()
            .map(Valued::local)
            .collect::<Lowered<Vec<_>>>()?;
        self.waits(runtime, locals, ty)
    }
}
