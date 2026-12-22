//! Which start program a native program gets (decision 0029). The one with TLS and HTTP/2 is
//! almost twice the size, so a program gets it only if code that it can reach performs `Http.open`,
//! `HttpsClient.open`, or `HttpParts.send`, which can send requests to `https` URLs, or an
//! operation of `HttpsServer` or `HttpSetup`, whose settings may have keys. The clients of Postgres
//! and of Kafka come with TLS in start programs of their own, and in one that has both, for a
//! program that can perform an operation of `Postgres` or `Kafka` (decisions 0034 and 0036). Regular
//! expressions are in all of them but the smallest (decision 0043).
//! The handlers of `main` hold every operation of an effect, so the compiled image says less than
//! the program does.

use std::collections::BTreeSet;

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

/// Something that only the start programs of programs that need it have. The names of the files list
/// the clients in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// TLS, HTTP/2, and regular expressions, which are there with every client as well.
    Tls,
    /// The client of Postgres.
    Postgres,
    /// The client of Kafka.
    Kafka,
}

impl Part {
    /// The module of the effect whose operations need a client, and the effect.
    fn effect(self) -> Option<(&'static str, &'static str)> {
        match self {
            Part::Tls => None,
            Part::Postgres => Some(("std/postgres", "Postgres")),
            Part::Kafka => Some(("std/kafka", "Kafka")),
        }
    }

    /// What it adds to the name of the file.
    fn suffix(self) -> &'static str {
        match self {
            Part::Tls => "",
            Part::Postgres => "-postgres",
            Part::Kafka => "-kafka",
        }
    }
}

/// A start program: what it has besides what every program needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Start(BTreeSet<Part>);

impl Start {
    /// The start programs without a client of another server.
    pub(crate) fn without_clients() -> [Start; 2] {
        [Start(BTreeSet::new()), Start(BTreeSet::from([Part::Tls]))]
    }

    /// Whether it can open connections with TLS.
    pub(crate) fn has_tls(&self) -> bool {
        !self.0.is_empty()
    }

    /// The name of its file next to `asterion`. The files for another machine than the one that
    /// `asterion` runs on end with the name of the machine.
    pub(crate) fn file(&self, machine: Machine) -> String {
        let mut name = "asterion-start".to_owned();
        if self.0.is_empty() {
            name.push_str("-plain");
        }
        name.extend(self.0.iter().map(|part| part.suffix()));
        if Machine::here() != Some(machine) {
            name.push('-');
            name.push_str(machine.name());
        }
        name
    }
}

/// Why the start program for `machine` is not there, and what builds it.
pub(crate) fn missing(start: &Start, machine: Machine, reason: &str) -> String {
    let Start(parts) = start;
    let is_here = Machine::here() == Some(machine);
    let name = machine.name();
    if parts.contains(&Part::Kafka) {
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
    Start(
        bodies(program)
            .flat_map(|body| needed_by(body, library))
            .collect(),
    )
}

/// Why `program` cannot become JavaScript, if it reaches something that only the native target has.
pub(crate) fn only_native(program: &Program, library: &Library) -> Option<String> {
    let Start(parts) = needed(program, library);
    if let Some((_, server)) = parts.into_iter().find_map(Part::effect) {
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
    bodies(program).any(uses_cryptography).then(|| {
        "this program uses cryptography of `std/crypto`, which only the native target has: use \
         `--target native`"
            .to_owned()
    })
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

/// Whether `expr` calls a function of `std/regex` (PRG-51).
fn is_regex(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::BuiltIn {
            function: BuiltIn::Regex(_),
            ..
        }
    )
}

/// What the operations in some code need.
fn needed_by(body: &Body, library: &Library) -> BTreeSet<Part> {
    let mut needed = BTreeSet::new();
    for (_, expr) in body.expressions.iter() {
        if is_regex(expr) {
            needed.insert(Part::Tls);
        }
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
            let effect = Some((module, name.as_str()));
            let clients = [Part::Postgres, Part::Kafka].into_iter();
            needed.extend(clients.filter(|client| client.effect() == effect));
            if WITH_TLS.contains(&(name.as_str(), operation.as_str())) {
                needed.insert(Part::Tls);
            }
        }
    }
    needed
}

#[cfg(test)]
mod tests {
    use asterion_codegen_native::Machine;

    use super::{Part, Start};

    // [PRG-28], [PRG-31]
    #[test]
    fn the_name_of_a_start_program_says_what_it_has() {
        let Some(machine) = Machine::here() else {
            return;
        };
        let name = |parts: &[Part]| Start(parts.iter().copied().collect()).file(machine);
        assert_eq!(name(&[]), "asterion-start-plain");
        assert_eq!(name(&[Part::Tls]), "asterion-start");
        assert_eq!(
            name(&[Part::Tls, Part::Postgres]),
            "asterion-start-postgres"
        );
        assert_eq!(name(&[Part::Kafka]), "asterion-start-kafka");
        assert_eq!(
            name(&[Part::Kafka, Part::Postgres]),
            "asterion-start-postgres-kafka"
        );
    }
}
