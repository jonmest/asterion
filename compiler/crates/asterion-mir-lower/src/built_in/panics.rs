//! Lowers `catch_panic`, which runs a function and gives back the message of a panic in it (MOD-30).

use asterion_abi::RuntimeFunction;
use asterion_core::{BuiltIn, Effects, ExprId, RunOperation, Ty};

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use asterion_mir::Value;
use asterion_mir::{Class, Statement};

impl Lowering<'_, '_> {
    /// A function that every target has itself, with the effects of its call.
    pub(crate) fn built_in_call(
        &mut self,
        function: BuiltIn,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        if let BuiltIn::Async(operation) = function {
            return self.async_operation(operation, arguments, effects);
        }
        if function == BuiltIn::Run(RunOperation::CatchPanic) {
            return self.catch_panic(arguments, effects);
        }
        if function == BuiltIn::Run(RunOperation::WithSystem) {
            return self.with_system(arguments, effects);
        }
        if let Some(web) = self.web_built_in(function, arguments, effects) {
            return web;
        }
        self.built_in(function, arguments)
    }

    /// `catch_panic(body)`: the runtime library runs the closure on a stack of its own, and gives
    /// back `Some(message)` if a panic ended it, or `None` if it came to its end. A stop signal of
    /// the closure goes on as it is.
    pub(crate) fn catch_panic(
        &mut self,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        let [body] = arguments else {
            return Err(Problem::Broken("`catch_panic` without one argument"));
        };
        let body = self.expression(*body)?;
        let Ty::Function { result, .. } = &body.ty else {
            return Err(Problem::Broken(
                "`catch_panic` of something that is not a function",
            ));
        };
        let objects = self.holds_objects(result)?;
        let handlers = self.handlers_or_zero(effects)?;
        let ty = self.option_type(Ty::String)?;
        let result = self.local("caught", Class::Object)?;
        let call = Value::Runtime(
            RuntimeFunction::CatchPanic,
            vec![body.local, handlers, objects],
        );
        self.emit(Statement::Let(result, call));
        self.check_stop_of(effects)?;
        Ok(Valued { local: result, ty })
    }
}
