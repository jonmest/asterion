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
    let bodies = program.functions.iter().map(|function| &function.body);
    let all = bodies.chain(program.tests.iter().map(|test| &test.body));
    all.map(|body| needed_by(body, library))
        .max()
        .unwrap_or(Start::Plain)
}

/// Why `program` cannot become JavaScript, if it reaches something that only the native target has.
pub(crate) fn only_native(program: &Program, library: &Library) -> Option<&'static str> {
    if needed(program, library) == Start::Postgres {
        return Some(
            "this program connects to Postgres, which only the native target can: use `--target \
             native`",
        );
    }
    let bodies = program.functions.iter().map(|function| &function.body);
    let mut all = bodies.chain(program.tests.iter().map(|test| &test.body));
    all.any(|body| uses_file_system(body, library)).then_some(
        "this program uses `FileSystem` of `std/files`, which only the native target has: use \
         `--target native`",
    )
}

/// Whether some code of the program itself performs an operation of `FileSystem`.
fn uses_file_system(body: &Body, library: &Library) -> bool {
    body.expressions.iter().any(|(_, expr)| {
        let Expr::Perform { effects, .. } = expr else {
            return false;
        };
        effects.row.parts().any(|effect| {
            let Ty::Effect { id, name, .. } = effect else {
                return false;
            };
            name == "FileSystem" && library.module_of(id.file) == Some("std/files")
        })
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
