//! Which start program a native program gets (decisions 0029 and 0036). There are three. The full
//! one has everything that talks to other machines and that not every program needs: TLS, HTTP/2,
//! the client of Postgres, `SQLite`, gRPC, compression, and regular expressions. It is about three times
//! the size of the plain one, so a program gets it only if code that it can reach performs
//! `Http.ask` or `Http.begin_call`, which can send requests to `https` URLs, `Tcp.open_tls`, or an operation of
//! `Postgres`, `Sqlite`, or `Grpc`, makes a `Tls`, without which no server has keys, or calls a function that makes
//! bytes smaller or back, one of `std/text/regex`, or one for a database in memory. The third one is the full one with the client of
//! Kafka, for a program that can perform an operation of `Kafka`.
//! The handlers of `main` hold every operation of an effect, so the compiled image says less than
//! the program does.

use asterion_codegen_native::Machine;
use asterion_compile::{Library, Program};
use asterion_core::{Body, BuiltIn, Expr, RunOperation, Ty};
use asterion_spec::library::{Known, names};

/// The operations that need TLS, with their effects.
const WITH_TLS: [(Known, &str); 3] = [
    (names::HTTP, "ask"),
    (names::HTTP, "begin_call"),
    (names::TCP, "open_tls"),
];

/// The effects whose operations need the client of another server, and the start program that has the
/// client.
const CLIENTS: [(Known, Start); 4] = [
    (names::POSTGRES, Start::Full),
    (names::SQLITE, Start::Full),
    (names::GRPC, Start::Full),
    (names::KAFKA, Start::Kafka),
];

/// A start program. Each has what the ones before it have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Start {
    /// What every program needs.
    Plain,
    /// TLS, HTTP/2, databases, gRPC, compression, and regular expressions as well.
    Full,
    /// The client of Kafka as well.
    Kafka,
}

impl Start {
    /// Whether it can open connections with TLS.
    pub(crate) fn has_tls(self) -> bool {
        self >= Start::Full
    }

    /// The name of its file next to `asterion`. The files for another machine than the one that
    /// `asterion` runs on end with the name of the machine.
    pub(crate) fn file(self, machine: Machine) -> String {
        let name = match self {
            Start::Plain => "asterion-start-plain",
            Start::Full => "asterion-start",
            Start::Kafka => "asterion-start-kafka",
        };
        if Machine::here() == Some(machine) {
            name.to_owned()
        } else {
            format!("{name}-{}", machine.name())
        }
    }
}

/// Why the start program for `machine` is not there, and where to get it.
pub(crate) fn missing(start: Start, machine: Machine, reason: &str) -> String {
    let recipe = recipe(start, machine);
    if start == Start::Kafka {
        return format!(
            "this program connects to Kafka, and the runtime library with the client of Kafka is \
             not installed: {reason}\n  {}",
            source(&recipe)
        );
    }
    if Machine::here() == Some(machine) {
        format!(
            "cannot read the runtime library of the native target at {reason}\n  {}",
            source(&recipe)
        )
    } else {
        format!(
            "the runtime library for {} is not installed: cannot read {reason}\n  {}",
            machine.name(),
            source(&recipe)
        )
    }
}

/// Where a start program comes from that is missing or does not fit: from the release that `asterion` is
/// of, or from `recipe`, for who works on Asterion.
pub(crate) fn source(recipe: &str) -> String {
    format!(
        "`install.sh` of a release puts it next to `asterion`, and `{recipe}` builds it in the \
         repository of Asterion"
    )
}

/// The command that builds the start program for `machine`.
pub(crate) fn recipe(start: Start, machine: Machine) -> String {
    let name = machine.name();
    match (start, Machine::here() == Some(machine)) {
        (Start::Kafka, true) => "just runtime-kafka".to_owned(),
        (Start::Kafka, false) => format!("just runtime-kafka {name}"),
        (Start::Plain | Start::Full, true) => "just runtime".to_owned(),
        (Start::Plain | Start::Full, false) => format!("just runtime-for {name}"),
    }
}

/// The start program that `program` needs. It has only what its start can reach.
pub(crate) fn needed(program: &Program, library: &Library) -> Start {
    bodies(program)
        .map(|body| needed_by(body, library))
        .max()
        .unwrap_or(Start::Plain)
}

/// The code of the functions, values, and tests of `program`.
fn bodies(program: &Program) -> impl Iterator<Item = &Body> {
    let functions = program.functions.iter().map(|function| &function.body);
    functions.chain(program.tests.iter().map(|test| &test.body))
}

/// Whether some code calls one of the wanted functions.
fn calls(body: &Body, wanted: impl Fn(BuiltIn) -> bool) -> bool {
    let mut all = body.expressions.iter();
    all.any(|(_, expr)| matches!(expr, Expr::BuiltIn { function, .. } if wanted(*function)))
}

/// The module and the name of the effect of each operation that some code performs, and the name of
/// the operation.
fn performed<'program>(
    body: &'program Body,
    library: &'program Library,
) -> impl Iterator<Item = (&'program str, &'program str, &'program str)> {
    body.expressions.iter().flat_map(|(_, expr)| {
        let Expr::Perform {
            operation, effects, ..
        } = expr
        else {
            return Vec::new();
        };
        let effects = effects.row.parts();
        let named = effects.filter_map(|effect| {
            let Ty::Effect { id, name, .. } = effect else {
                return None;
            };
            let module = library.place_of(id.file, name).unwrap_or_default();
            Some((module, name.as_str(), operation.as_str()))
        });
        named.collect()
    })
}

/// Whether some code makes a `Tls`, the keys of a server.
fn makes_keys(body: &Body, library: &Library) -> bool {
    let mut all = body.expressions.iter();
    all.any(|(_, expr)| {
        let Expr::Create {
            ty: Ty::Named { id, name, .. },
            ..
        } = expr
        else {
            return false;
        };
        let module = library.place_of(id.file, name).unwrap_or_default();
        (module, name.as_str()) == (names::HTTP_TLS.module, names::HTTP_TLS.name)
    })
}

/// The start program that some code needs.
fn needed_by(body: &Body, library: &Library) -> Start {
    let is_full = |function| {
        matches!(
            function,
            BuiltIn::Compress(_)
                | BuiltIn::Regex(_)
                | BuiltIn::Sqlite(_)
                | BuiltIn::Run(RunOperation::WithSystem)
        )
    };
    let least = if calls(body, is_full) || makes_keys(body, library) {
        Start::Full
    } else {
        Start::Plain
    };
    let needed = performed(body, library).map(|(module, effect, operation)| {
        let mut clients = CLIENTS.into_iter();
        let is_it = |known: Known| (known.module, known.name) == (module, effect);
        let client = clients.find(|(known, _)| is_it(*known));
        let mut with_tls = WITH_TLS.into_iter();
        match client {
            Some((_, start)) => start,
            None if with_tls.any(|(known, name)| is_it(known) && name == operation) => Start::Full,
            None => Start::Plain,
        }
    });
    needed.max().unwrap_or(least).max(least)
}

#[cfg(test)]
mod tests {
    use asterion_codegen_native::Machine;

    use super::{Start, recipe};

    // [PRG-28], [PRG-31]
    #[test]
    fn the_name_of_a_start_program_says_what_it_has() {
        let Some(machine) = Machine::here() else {
            return;
        };
        assert_eq!(Start::Plain.file(machine), "asterion-start-plain");
        assert_eq!(Start::Full.file(machine), "asterion-start");
        assert_eq!(Start::Kafka.file(machine), "asterion-start-kafka");
    }

    // [ARC-18]
    #[test]
    fn a_start_program_is_built_with_the_command_for_its_parts_and_its_machine() {
        let Some(here) = Machine::here() else {
            return;
        };
        assert_eq!(recipe(Start::Full, here), "just runtime");
        assert_eq!(recipe(Start::Kafka, here), "just runtime-kafka");
        let others = Machine::ALL.into_iter().filter(|other| *other != here);
        for other in others {
            let name = other.name();
            assert_eq!(
                recipe(Start::Plain, other),
                format!("just runtime-for {name}")
            );
            assert_eq!(
                recipe(Start::Kafka, other),
                format!("just runtime-kafka {name}")
            );
        }
    }
}
