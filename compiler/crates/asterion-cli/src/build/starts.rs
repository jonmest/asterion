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

/// The module of the effect that looks into the running program, and the effect.
const INSPECT: (&str, &str) = ("std/inspect", "Inspect");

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
    let all: Vec<_> = bodies(program)
        .flat_map(|body| performed(body, library))
        .collect();
    let reaches = |(module, effect): (&str, &str)| {
        all.iter()
            .any(|found| (found.module, found.effect) == (module, effect))
    };
    if reaches(POSTGRES) {
        Some(
            "this program connects to Postgres, which only the native target can: use `--target \
             native`",
        )
    } else if reaches(INSPECT) {
        Some(
            "this program looks into itself with `Inspect`, which only the native target can: use \
             `--target native`",
        )
    } else {
        None
    }
}

fn bodies(program: &Program) -> impl Iterator<Item = &Body> {
    let bodies = program.functions.iter().map(|function| &function.body);
    bodies.chain(program.tests.iter().map(|test| &test.body))
}

/// The start program that the operations in some code need.
fn needed_by(body: &Body, library: &Library) -> Start {
    let needed = performed(body, library).map(|found| {
        if (found.module, found.effect) == POSTGRES {
            Start::Postgres
        } else if WITH_TLS.contains(&(found.effect, found.operation)) {
            Start::Full
        } else {
            Start::Plain
        }
    });
    needed.max().unwrap_or(Start::Plain)
}

/// An operation that code performs.
struct Performed<'program> {
    /// The module of the library that declares its effect, or no text.
    module: &'program str,
    effect: &'program str,
    operation: &'program str,
}

/// The operations in some code, once for each effect of the row that they may belong to.
fn performed<'program>(
    body: &'program Body,
    library: &'program Library,
) -> impl Iterator<Item = Performed<'program>> {
    let performed = body.expressions.iter().filter_map(|(_, expr)| {
        let Expr::Perform {
            operation, effects, ..
        } = expr
        else {
            return None;
        };
        Some((operation, effects))
    });
    performed.flat_map(|(operation, effects)| {
        effects.row.parts().filter_map(|effect| {
            let Ty::Effect { id, name, .. } = effect else {
                return None;
            };
            Some(Performed {
                module: library.module_of(id.file).unwrap_or_default(),
                effect: name,
                operation,
            })
        })
    })
}
