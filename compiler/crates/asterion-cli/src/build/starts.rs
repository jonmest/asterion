//! Which start program a native program gets (decision 0029). The one with TLS and HTTP/2 is
//! almost twice the size, so a program gets it only if code that it can reach performs `Http.open`,
//! `HttpsClient.open`, or `HttpParts.send`, which can send requests to `https` URLs, or an
//! operation of `HttpsServer` or `HttpSetup`, whose settings may have keys. The client of Postgres
//! comes with TLS in a third one, for a program that can perform an operation of `Postgres`
//! (decision 0034).
//! The handlers of `main` hold every operation of an effect, so the compiled image says less than
//! the program does.

use asterion_codegen_native::Machine;
use asterion_compile::{Library, Program};
use asterion_core::{Body, BuiltIn, Expr, Ty};

/// The operations that need TLS, with their effects.
const WITH_TLS: [(&str, &str); 6] = [
    ("Http", "open"),
    ("HttpParts", "send"),
    ("HttpsServer", "listen"),
    ("HttpsServer", "listen_in_parts"),
    ("HttpSetup", "listen"),
    ("HttpsClient", "open"),
];

/// The module of the effect whose operations need the client of Postgres, and the effect.
const POSTGRES: (&str, &str) = ("std/postgres", "Postgres");

/// A start program. A later one has all that the ones before it have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Start {
    /// Without TLS and HTTP/2.
    Plain,
    /// With TLS and HTTP/2.
    Full,
    /// With TLS, HTTP/2, and the client of Postgres.
    Postgres,
}

impl Start {
    /// The name of its file next to `asterion`. The files for another machine than the one that
    /// `asterion` runs on end with the name of the machine.
    pub(crate) fn file(self, machine: Machine) -> String {
        let name = match self {
            Start::Plain => "asterion-start-plain",
            Start::Full => "asterion-start",
            Start::Postgres => "asterion-start-postgres",
        };
        if Machine::here() == Some(machine) {
            name.to_owned()
        } else {
            format!("{name}-{}", machine.name())
        }
    }
}

/// The start program that `program` needs. It has only what its start can reach.
pub(crate) fn needed(program: &Program, library: &Library) -> Start {
    bodies(program)
        .map(|body| needed_by(body, library))
        .max()
        .unwrap_or(Start::Plain)
}

/// Why `program` cannot become JavaScript, if it reaches something that only the native target has.
pub(crate) fn only_native(program: &Program, library: &Library) -> Option<&'static str> {
    if needed(program, library) == Start::Postgres {
        return Some(
            "this program connects to Postgres, which only the native target can: use `--target native`",
        );
    }
    bodies(program).any(uses_cryptography).then_some(
        "this program uses cryptography of `std/crypto`, which only the native target has: use \
         `--target native`",
    )
}

/// The code of the functions, values, and tests of `program`.
fn bodies(program: &Program) -> impl Iterator<Item = &Body> {
    let functions = program.functions.iter().map(|function| &function.body);
    functions.chain(program.tests.iter().map(|test| &test.body))
}

/// Whether some code calls a function of cryptography (PRG-36).
fn uses_cryptography(body: &Body) -> bool {
    let mut all = body.expressions.iter();
    all.any(|(_, expr)| {
        matches!(
            expr,
            Expr::BuiltIn {
                function: BuiltIn::Crypto(_),
                ..
            }
        )
    })
}

/// The start program that the operations in some code need.
fn needed_by(body: &Body, library: &Library) -> Start {
    let mut needed = Start::Plain;
    for (_, expr) in body.expressions.iter() {
        let Expr::Perform {
            operation, effects, ..
        } = expr
        else {
            continue;
        };
        for effect in effects.row.parts() {
            let Ty::Effect { id, name, .. } = effect else {
                continue;
            };
            let module = library.module_of(id.file).unwrap_or_default();
            if (module, name.as_str()) == POSTGRES {
                needed = needed.max(Start::Postgres);
            } else if WITH_TLS.contains(&(name.as_str(), operation.as_str())) {
                needed = needed.max(Start::Full);
            }
        }
    }
    needed
}
