//! Which start program a native program gets (decisions 0029 and 0036). There are three. The full one
//! has everything that talks to other machines and that not every program needs: TLS, HTTP/2, the
//! client of Postgres, compression, and regular expressions. It is about twice the size of the plain one, so a program
//! gets it only if code that it can reach performs `Http.open`, `HttpsClient.open`, or
//! `HttpParts.send`, which can send requests to `https` URLs, an operation of `HttpsServer` or
//! `HttpSetup`, whose settings may have keys, or an operation of `Postgres`, or calls a function
//! that makes bytes smaller or back or one of `std/regex`. The third one is the full one with the client of Kafka, for a
//! program that can perform an operation of `Kafka`.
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

/// The effects whose operations need the client of another server: the module, the name, and the
/// start program that has the client.
const CLIENTS: [(&str, &str, Start); 2] = [
    ("std/postgres", "Postgres", Start::Full),
    ("std/kafka", "Kafka", Start::Kafka),
];

/// A start program. Each has what the ones before it have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Start {
    /// What every program needs.
    Plain,
    /// TLS, HTTP/2, the client of Postgres, compression, and regular expressions as well.
    Full,
    /// The client of Kafka as well.
    Kafka,
}

impl Start {
    /// The start programs that `just runtime` builds, which are all but the one with Kafka.
    pub(crate) const USUAL: [Start; 2] = [Start::Plain, Start::Full];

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

/// Why the start program for `machine` is not there, and what builds it.
pub(crate) fn missing(start: Start, machine: Machine, reason: &str) -> String {
    let is_here = Machine::here() == Some(machine);
    let name = machine.name();
    if start == Start::Kafka {
        let recipe = if is_here {
            "just runtime-kafka".to_owned()
        } else {
            format!("just runtime-kafka {name}")
        };
        return format!(
            "this program connects to Kafka, and the runtime library with the client of Kafka is \
             not installed: {reason}\n  `{recipe}` in the repository of Asterion builds it"
        );
    }
    if is_here {
        format!(
            "cannot read the runtime library of the native target at {reason}\n  \
             `just runtime` builds it"
        )
    } else {
        format!(
            "the runtime library for {name} is not installed: cannot read {reason}\n  \
             `just runtime-for {name}` builds it"
        )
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
pub(crate) fn only_native(program: &Program, library: &Library) -> Option<String> {
    if let Some(server) = bodies(program).find_map(|body| client_of(body, library)) {
        return Some(format!(
            "this program connects to {server}, which only the native target can: use \
             `--target native`"
        ));
    }
    if bodies(program).any(|body| uses_file_system(body, library)) {
        return Some(
            "this program uses `FileSystem` of `std/files`, which only the native target has: use \
             `--target native`"
                .to_owned(),
        );
    }
    let calls = |wanted: fn(BuiltIn) -> bool| bodies(program).any(|body| calls(body, wanted));
    // Cryptography (PRG-36) and compression (PRG-73).
    let what = if calls(|function| matches!(function, BuiltIn::Crypto(_))) {
        "cryptography of `std/crypto`"
    } else if calls(|function| matches!(function, BuiltIn::Compress(_))) {
        "`std/compress`"
    } else {
        return None;
    };
    Some(format!(
        "this program uses {what}, which only the native target has: use `--target native`"
    ))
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
            let module = library.module_of(id.file).unwrap_or_default();
            Some((module, name.as_str(), operation.as_str()))
        });
        named.collect()
    })
}

/// The server whose client some code needs.
fn client_of(body: &Body, library: &Library) -> Option<&'static str> {
    performed(body, library).find_map(|(module, effect, _)| {
        let mut clients = CLIENTS.into_iter();
        clients
            .find(|client| (client.0, client.1) == (module, effect))
            .map(|client| client.1)
    })
}

/// Whether some code of the program itself performs an operation of `FileSystem`.
fn uses_file_system(body: &Body, library: &Library) -> bool {
    performed(body, library)
        .any(|(module, effect, _)| (module, effect) == ("std/files", "FileSystem"))
}

/// The start program that some code needs.
fn needed_by(body: &Body, library: &Library) -> Start {
    let is_full = |function| matches!(function, BuiltIn::Compress(_) | BuiltIn::Regex(_));
    let least = if calls(body, is_full) {
        Start::Full
    } else {
        Start::Plain
    };
    let needed = performed(body, library).map(|(module, effect, operation)| {
        let mut clients = CLIENTS.into_iter();
        let client = clients.find(|client| (client.0, client.1) == (module, effect));
        match client {
            Some((_, _, start)) => start,
            None if WITH_TLS.contains(&(effect, operation)) => Start::Full,
            None => Start::Plain,
        }
    });
    needed.max().unwrap_or(least).max(least)
}

#[cfg(test)]
mod tests {
    use asterion_codegen_native::Machine;

    use super::Start;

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
}
