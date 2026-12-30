//! Lowers the built-in functions of `std/net/http` that know the request of a task (PRG-19), and those
//! for what servers have to say (PRG-299).

use asterion_abi::RuntimeFunction;
use asterion_core::{
    BuiltIn, Definition, Effects, ExprId, HttpOperation, Integer, NoticeOperation, RunOperation, Ty,
};

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use asterion_mir::{Class, LocalId, Statement, Value};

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
            (BuiltIn::Http(HttpOperation::Panic), _) => {
                Some(self.of_the_library(RuntimeFunction::HttpPanic, arguments))
            }
            (BuiltIn::Http(HttpOperation::Notices(operation)), _) => {
                Some(self.notices(operation, arguments))
            }
            _ => None,
        }
    }

    /// `http_call_handler(request, handler)`: the runtime library notes the request of the task,
    /// calls the closure with the request, and gives back whether an answer in parts has begun, or the
    /// stop signal of the closure.
    fn http_call_handler(&mut self, arguments: &[ExprId], effects: &Effects) -> Lowered<Valued> {
        let [asked, handler] = arguments else {
            return Err(Problem::Broken("`http_call_handler` without two arguments"));
        };
        let asked = self.expression(*asked)?;
        let handler = self.expression(*handler)?;
        let handlers = self.handlers_or_zero(effects)?;
        let result = self.local("handled", Class::Object)?;
        let call = Value::Runtime(
            RuntimeFunction::HttpCallHandler,
            vec![asked.local, handler.local, handlers],
        );
        self.emit(Statement::Let(result, call));
        self.check_stop_of(effects)?;
        Ok(Valued {
            local: result,
            ty: object(),
        })
    }

    /// `http_asked()` or `http_answering()`: an `Option` of the request of the task.
    fn http_asked(&mut self, function: RuntimeFunction) -> Lowered<Valued> {
        let asked = self.request_type()?;
        let ty = self.option_type(asked)?;
        self.assign("asked", ty, Value::Runtime(function, Vec::new()))
    }

    /// A function of `std/observe/inner/notices`.
    fn notices(&mut self, operation: NoticeOperation, arguments: &[ExprId]) -> Lowered<Valued> {
        let function = match operation {
            NoticeOperation::Begin => {
                let begun = Value::Runtime(RuntimeFunction::NoticesBegin, Vec::new());
                return self.assign("notices", Ty::Integer(Integer::I64), begun);
            }
            NoticeOperation::Next => {
                let locals = self.locals_of(arguments)?;
                return self.waits(RuntimeFunction::NoticesNext, locals, object());
            }
            NoticeOperation::NextNow => {
                return self.of_the_library(RuntimeFunction::NoticesNextNow, arguments);
            }
            NoticeOperation::Say => RuntimeFunction::NoticesSay,
            NoticeOperation::End => RuntimeFunction::NoticesEnd,
            NoticeOperation::Forget => RuntimeFunction::NoticesForget,
        };
        let locals = self.locals_of(arguments)?;
        self.runtime_nothing(function, locals)
    }

    /// A function that gives an object whose type only the library knows, without waiting.
    fn of_the_library(
        &mut self,
        function: RuntimeFunction,
        arguments: &[ExprId],
    ) -> Lowered<Valued> {
        let locals = self.locals_of(arguments)?;
        self.assign("found", object(), Value::Runtime(function, locals))
    }

    fn locals_of(&mut self, arguments: &[ExprId]) -> Lowered<Vec<LocalId>> {
        let locals = arguments.iter();
        locals
            .map(|argument| Ok(self.expression(*argument)?.local))
            .collect()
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

/// Any type that is an object: the library has types of its own for what these functions give, and the
/// function around each says which one it is.
fn object() -> Ty {
    Ty::Array(Box::new(Ty::Integer(Integer::U8)))
}
