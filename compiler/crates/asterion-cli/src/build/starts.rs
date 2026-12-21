//! Which start program a native program gets (decision 0029). The one with TLS and HTTP/2 is
//! almost twice the size, so a program gets it only if code that it can reach performs `Http.open`,
//! `HttpsClient.open`, or `HttpParts.send`, which can send requests to `https` URLs, or an operation of `HttpsServer`
//! or `HttpSetup`, whose settings may have keys.
//! The handlers of `main` hold every operation of an effect, so the compiled image says less than
//! the program does.

use asterion_codegen_native::Machine;
use asterion_compile::Program;
use asterion_core::{Body, Expr, Ty};

/// The operations that need TLS, with their effects.
const WITH_TLS: [(&str, &str); 6] = [
    ("Http", "open"),
    ("HttpParts", "send"),
    ("HttpsServer", "listen"),
    ("HttpsServer", "listen_in_parts"),
    ("HttpSetup", "listen"),
    ("HttpsClient", "open"),
];

/// A start program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Start {
    /// Without TLS and HTTP/2.
    Plain,
    /// With TLS and HTTP/2.
    Full,
}

impl Start {
    /// The name of its file next to `asterion`. The files for another machine than the one that
    /// `asterion` runs on end with the name of the machine.
    pub(crate) fn file(self, machine: Machine) -> String {
        let name = match self {
            Start::Plain => "asterion-start-plain",
            Start::Full => "asterion-start",
        };
        if Machine::here() == Some(machine) {
            name.to_owned()
        } else {
            format!("{name}-{}", machine.name())
        }
    }
}

/// The start program that `program` needs. It has only what its start can reach.
pub(crate) fn needed(program: &Program) -> Start {
    let bodies = program.functions.iter().map(|function| &function.body);
    let mut all = bodies.chain(program.tests.iter().map(|test| &test.body));
    if all.any(needs_tls) {
        Start::Full
    } else {
        Start::Plain
    }
}

/// Whether code performs an operation that needs TLS.
fn needs_tls(body: &Body) -> bool {
    body.expressions.iter().any(|(_, expr)| {
        let Expr::Perform {
            operation, effects, ..
        } = expr
        else {
            return false;
        };
        effects.row.parts().any(|effect| {
            let Ty::Effect { name, .. } = effect else {
                return false;
            };
            WITH_TLS.contains(&(name.as_str(), operation.as_str()))
        })
    })
}
