//! Lowers the built-in functions of `std/http` that know the request of a task (PRG-19), and the
//! bytes that a reader of a stream gives back (PRG-24).

use asterion_abi::RuntimeFunction;
use asterion_core::{
    BuiltIn, Definition, Effects, ExprId, HttpOperation, Integer, RunOperation, Ty,
};

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use asterion_mir::Value;
use asterion_mir::{Class, Statement};

impl Lowering<'_, '_> {
    /// A built-in function of `std/http`, or the one that answers a call of gRPC, or `None` for another one.
    pub(crate) fn web_built_in(
        &mut self,
        function: BuiltIn,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Option<Lowered<Valued>> {
        match (function, arguments) {
            (BuiltIn::Run(RunOperation::HttpCallHandler), _) => {
                Some(self.http_call_handler(arguments, effects))
            }
            (BuiltIn::Run(RunOperation::GrpcCallHandler), _) => {
                Some(self.grpc_call_handler(arguments, effects))
            }
            (BuiltIn::Http(HttpOperation::Asked), _) => {
                Some(self.http_asked(RuntimeFunction::HttpAsked))
            }
            (BuiltIn::Http(HttpOperation::Answering), _) => {
                Some(self.http_asked(RuntimeFunction::HttpAnswering))
            }
            (BuiltIn::Http(HttpOperation::Kept), _) => Some(self.http_kept(arguments)),
            (BuiltIn::Http(HttpOperation::Keep), _) => Some(self.http_keep(arguments)),
            (BuiltIn::Http(HttpOperation::WriteFailure), _) => {
                Some(self.http_write_failure(arguments))
            }
            _ => None,
        }
    }

    /// `http_call_handler(asked, handler)`: the runtime library notes the request of the task,
    /// calls the closure with the request, and gives back `Some(response)`, `None` if the request
    /// was answered in parts, or the stop signal of the closure.
    fn http_call_handler(&mut self, arguments: &[ExprId], effects: &Effects) -> Lowered<Valued> {
        let [asked, handler] = arguments else {
            return Err(Problem::Broken("`http_call_handler` without two arguments"));
        };
        let asked = self.expression(*asked)?;
        let handler = self.expression(*handler)?;
        let response = response_of(&handler.ty)?;
        let ty = self.option_type(response)?;
        let handlers = self.handlers_or_zero(effects)?;
        let result = self.local("answered", Class::Object)?;
        let call = Value::Runtime(
            RuntimeFunction::HttpCallHandler,
            vec![asked.local, handler.local, handlers],
        );
        self.emit(Statement::Let(result, call));
        self.check_stop_of(effects)?;
        Ok(Valued { local: result, ty })
    }

    /// `http_asked()` or `http_answering()`: an `Option` of the request of the task.
    fn http_asked(&mut self, function: RuntimeFunction) -> Lowered<Valued> {
        let asked = self.asked_type()?;
        let ty = self.option_type(asked)?;
        self.assign("asked", ty, Value::Runtime(function, Vec::new()))
    }

    /// `http_kept(stream)`: the bytes given back for the stream.
    fn http_kept(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [stream] = arguments else {
            return Err(Problem::Broken("`http_kept` without one argument"));
        };
        let stream = self.expression(*stream)?;
        let bytes = Ty::Array(Box::new(Ty::Integer(Integer::U8)));
        let value = Value::Runtime(RuntimeFunction::HttpKept, vec![stream.local]);
        self.assign("kept", bytes, value)
    }

    /// `http_keep(stream, bytes)`: gives back bytes for the stream.
    fn http_keep(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [stream, bytes] = arguments else {
            return Err(Problem::Broken("`http_keep` without two arguments"));
        };
        let stream = self.expression(*stream)?;
        let bytes = self.expression(*bytes)?;
        let value = Value::Runtime(RuntimeFunction::HttpKeep, vec![stream.local, bytes.local]);
        self.local_value("done", Class::Number, value)?;
        self.unit()
    }

    /// `http_write_failure(text)`: writes a failure to the standard error.
    fn http_write_failure(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [text] = arguments else {
            return Err(Problem::Broken("`http_write_failure` without one argument"));
        };
        let text = self.expression(*text)?;
        let value = Value::Runtime(RuntimeFunction::HttpWriteFailure, vec![text.local]);
        self.local_value("done", Class::Number, value)?;
        self.unit()
    }

    /// The type `Asked` of `std/http`.
    fn asked_type(&self) -> Lowered<Ty> {
        let declaration = self.context.core.declared.types.iter().find(|declaration| {
            declaration.name == "Asked"
                && matches!(
                    &declaration.definition,
                    Definition::Wrapper(Ty::Named { .. }) | Definition::Record(_)
                )
                && declaration.type_parameters.is_empty()
        });
        let Some(declaration) = declaration else {
            return Err(Problem::Broken("`std/http` has no type `Asked`"));
        };
        Ok(Ty::Named {
            id: declaration.id,
            name: declaration.name.clone(),
            arguments: Box::new([]),
        })
    }
}

/// The type `Response` in the type of a request function, `fn(Request) -> Result[Response, _]`.
fn response_of(handler: &Ty) -> Lowered<Ty> {
    let Ty::Function { result, .. } = handler else {
        return Err(Problem::Broken(
            "`http_call_handler` of something that is not a function",
        ));
    };
    let Ty::Named { arguments, .. } = &**result else {
        return Err(Problem::Broken("a request function that gives no `Result`"));
    };
    arguments
        .first()
        .cloned()
        .ok_or(Problem::Broken("a request function that gives no `Result`"))
}
