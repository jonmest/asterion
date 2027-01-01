//! Writes a service as an effect, with a function for each side of its calls.

use std::fmt::Write as _;

use super::module::{self, Writer};
use crate::files;
use crate::names;
use crate::read::tree::{File, Method, Service, Side};

/// A method with what it is called in the program.
struct Named<'file> {
    method: &'file Method,
    /// The name of the operation.
    name: String,
    /// The name of its parameter.
    parameter: &'static str,
    /// The function of `std/net/grpc/stubs` that asks.
    ask: &'static str,
    /// The function of `std/net/grpc/stubs` that answers.
    answer: &'static str,
}

impl Writer<'_> {
    pub(super) fn service(&mut self, file: &File, service: &Service) {
        let mut effect = names::of_type(&service.name);
        // A message can have the same name.
        if self.types.another(effect.clone()) != effect {
            effect = self.types.another(format!("{effect}Service"));
        }
        let given = service
            .methods
            .iter()
            .map(|method| names::snake(&method.name));
        let given = names::different(given, []);
        let methods: Vec<Named<'_>> = service
            .methods
            .iter()
            .zip(given)
            .map(|(method, name)| named(method, name))
            .collect();
        self.effect(service, &effect, &methods);
        let whole = files::within(&file.package, &service.name);
        self.caller(&whole, &effect, &methods);
        self.answerer(file, &whole, &effect, &methods);
    }

    fn effect(&mut self, service: &Service, effect: &str, methods: &[Named<'_>]) {
        self.line("");
        self.comment(&service.comment, &[]);
        self.line(&format!("pub effect {effect} {{"));
        for named in methods {
            let note = "Do not use it any more: it is there for older programs.".to_owned();
            let notes = if named.method.is_deprecated {
                vec![note]
            } else {
                Vec::new()
            };
            self.comment(&named.method.comment, &notes);
            let (name, parameter) = (&named.name, named.parameter);
            let request = self.side(&named.method.request);
            let answer = self.side(&named.method.answer);
            // A stream says itself what goes wrong.
            let fails = if named.method.answer.is_stream {
                ""
            } else {
                " does Fail[grpc.Status]"
            };
            self.line(&format!(
                "  fn {name}({parameter}: {request}) -> {answer}{fails}"
            ));
        }
        self.line("}");
    }

    fn side(&self, side: &Side) -> String {
        let name = self.type_name(&side.message);
        if side.is_stream {
            format!("grpc.MessageStream[{name}]")
        } else {
            name
        }
    }

    /// Writes the handler that sends each operation to a server.
    fn caller(&mut self, whole: &str, effect: &str, methods: &[Named<'_>]) {
        let name = names::snake(effect);
        let mut clauses = String::new();
        for named in methods {
            let Named {
                method,
                name,
                parameter,
                ask,
                ..
            } = named;
            let calls = if method.request.is_stream {
                "scope, "
            } else {
                ""
            };
            // An answer that is a stream says itself what goes wrong.
            let fails = if method.answer.is_stream { "" } else { "?" };
            writeln!(
                clauses,
                "    {effect}.{name}({parameter}) => stubs.{ask}({calls}target, \
                 \"/{whole}/{}\", {parameter}){fails}",
                method.name
            )
            .ok();
        }
        // What sends the messages of a stream goes on beside the code that asked.
        let sends = methods.iter().any(|named| named.method.request.is_stream);
        let sending = if sends {
            "  with scope = stubs.sending\n"
        } else {
            ""
        };
        writeln!(
            self.out,
            "\n/// Runs `body` with each operation of `{effect}` sent to the server at `target`.\n\
             pub fn {name}_at[T, E](\n  target: grpc.Target,\n  body: fn() -> T does ({effect}, \
             E),\n) -> T does grpc.Grpc, Async, E {{\n{sending}  handle body() {{\n{clauses}  }}\n}}"
        )
        .ok();
    }

    /// Writes the service for `grpc.serve`.
    fn answerer(&mut self, file: &File, whole: &str, effect: &str, methods: &[Named<'_>]) {
        let name = names::snake(effect);
        let name = name.strip_suffix("_service").unwrap_or(&name);
        let mut arms = String::new();
        for named in methods {
            let Named {
                method,
                name,
                parameter,
                answer,
                ..
            } = named;
            writeln!(
                arms,
                "      \"{}\" => call.{answer}(fn({parameter}) {effect}.{name}({parameter}){})",
                method.name,
                if method.answer.is_stream { "" } else { "?" }
            )
            .ok();
        }
        writeln!(
            self.out,
            "\n/// The service `{effect}` for `grpc.serve`. `code` is the handler of `{effect}` \
             that answers, and\n/// is around each call. If it fails, only its call does.\npub fn {name}_service[\n  X: \
             Display + CanRetry,\n  Y: Display + CanRetry,\n  Z: Display + CanRetry,\n  E,\n](\n  code: kept \
             fn(fn() -> stubs.Answered does ({effect}, Async)) -> stubs.Answered does (\n    \
             grpc.GrpcCaller,\n    Async,\n    Fail[grpc.Status],\n    Fail[X],\n    Fail[Y],\n    \
             Fail[Z],\n    E,\n  ),\n) -> grpc.Service[E] {{\n  \
             stubs.service(\"{whole}\", {}, fn(call) code(fn() {{\n    match call.method() \
             {{\n{arms}      _ => call.answer_unknown()\n    }}\n  }})?)\n}}",
            module::description_of(&file.path),
        )
        .ok();
    }
}

fn named(method: &Method, name: String) -> Named<'_> {
    let (ask, answer) = match (method.request.is_stream, method.answer.is_stream) {
        (false, false) => ("ask", "answer"),
        (false, true) => ("ask_for_many", "answer_with_many"),
        (true, false) => ("send_many", "answer_many"),
        (true, true) => ("exchange_many", "answer_many_with_many"),
    };
    Named {
        method,
        name,
        parameter: if method.request.is_stream {
            "requests"
        } else {
            "request"
        },
        ask,
        answer,
    }
}
