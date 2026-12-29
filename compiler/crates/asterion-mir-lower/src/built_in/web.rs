//! Lowers the built-in functions of `std/net/http` that know the request of a task (PRG-19).

use asterion_abi::RuntimeFunction;
use asterion_core::{BuiltIn, Definition, Effects, ExprId, HttpOperation, RunOperation, Ty};

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use asterion_mir::Value;
use asterion_mir::{Class, Statement};

impl Lowering<'_, '_> {
    /// A built-in function of `std/net/http`, or the one that answers a call of gRPC, or `None` for another one.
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
            (BuiltIn::Http(HttpOperation::WriteFailure), _) => {
                Some(self.http_write_failure(arguments))
            }
            _ => None,
        }
    }

    /// `http_call_handler(request, handler)`: the runtime library notes the request of the task,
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
        let asked = self.request_type()?;
        let ty = self.option_type(asked)?;
        self.assign("asked", ty, Value::Runtime(function, Vec::new()))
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

    /// The type `Request` of `std/net/http`: the one that knows the request that arrived.
    fn request_type(&self) -> Lowered<Ty> {
        let mut types = self.context.core.declared.types.iter();
        let declaration = types.find(|declaration| {
            let Definition::Record(fields) = &declaration.definition else {
                return false;
            };
            declaration.name == "Request" && fields.iter().any(|field| field.name == "arrival")
        });
        let Some(declaration) = declaration else {
            return Err(Problem::Broken("`std/net/http` has no type `Request`"));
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
