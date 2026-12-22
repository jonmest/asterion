//! Programs that use Kafka (PRG-31), on the native target. A server of the tests speaks the
//! protocol, so they need no Kafka. Those that run a program need the start program with the client
//! of Kafka next to `asterion`, which `just runtime-kafka` builds. Without it they pass and do
//! nothing, and the last lines of `just test` say so. One more test runs only when `ASTERION_TEST_KAFKA` holds the
//! servers of a real one, such as `plaintext://127.0.0.1:9092`, with a topic `asterion-test` that
//! has several partitions. `KAFKA_USER` and `KAFKA_PASSWORD` are for a login with SCRAM-SHA-256.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Lines};
use std::path::{Path, PathBuf};
use std::process::{self, Child, ChildStdout, Command, Output, Stdio};

use super::server::{Fault, Server};
use crate::files::folder;

/// Whether the start program with the client of Kafka is there. `just test` prints the answer.
fn has_client() -> bool {
    let compiler = Path::new(env!("CARGO_BIN_EXE_asterion"));
    let is_there = compiler.with_file_name("asterion-start-kafka").is_file();
    let line = if is_there {
        "the tests of programs with Kafka ran"
    } else {
        "the tests of programs with Kafka were skipped: there is no `asterion-start-kafka`, which \
         `just runtime-kafka` builds"
    };
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kafka-tests.txt");
    folder::write(&file, &format!("{line}\n"));
    is_there
}

/// Runs `asterion` with these arguments and the servers of Kafka.
fn asterion(arguments: &[&str], servers: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(arguments)
        .env("KAFKA_SERVERS", servers)
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap()
}

/// The program next to this file that talks to the server of the tests.
fn scripted() -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/services/kafka");
    folder
        .join("scripted/main.ast")
        .to_str()
        .unwrap()
        .to_owned()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

// [PRG-31]
#[test]
fn a_program_sends_messages_and_gets_again_what_it_did_not_finish() {
    if !has_client() {
        return;
    }
    Server::during(Fault::None, |server| {
        let output = asterion(
            &["run", "--target", "native", &scripted()],
            &server.servers(),
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let unreadable = "the message orders/0/1 cannot be read: ";
        let printed = text(&output.stdout);
        let lines: Vec<&str> = printed
            .lines()
            .map(|line| line.strip_prefix(unreadable).map_or(line, |_| unreadable))
            .collect();
        let expected = [
            "[\"orders/0/0\", \"orders/0/1\", \"orders/0/2\"]",
            "orders/0/0 ada new",
            "Order { id: 7 }",
            "orders/0/1 bob none",
            unreadable,
            "Err(Stopped)",
            "orders/0/1 bob none",
            unreadable,
            "orders/0/2  none",
            "Order { id: 9 }",
            "Err(Stopped)",
        ];
        assert_eq!(lines, expected);
        // The last message is not done, and both members left the group.
        assert_eq!(server.counts(), (3, Some(2), 2));
    });
}

// [PRG-31]
#[test]
fn a_damaged_message_is_a_failure_and_not_left_out() {
    if !has_client() {
        return;
    }
    let program = built("kafka_damaged", include_str!("damaged/main.ast"));
    Server::during(Fault::Damage, |server| {
        let output = Command::new(&program)
            .env("KAFKA_SERVERS", server.servers())
            .output()
            .unwrap();
        let printed = text(&output.stdout);
        let lines: Vec<&str> = printed.lines().collect();
        let [first, failures @ ..] = &lines[..] else {
            panic!("{printed}{}", text(&output.stderr));
        };
        assert_eq!(*first, "orders/0/0");
        // The second one begins at the damaged message.
        assert_eq!(failures.len(), 2, "{printed}{}", text(&output.stderr));
        for failure in failures {
            let expected = "failed: the next message of `orders/0` cannot be read: ";
            assert!(failure.starts_with(expected), "{failure}");
        }
        // Neither the damaged message nor the one after it is done.
        assert_eq!(server.counts(), (3, Some(1), 2));
    });
}

// [PRG-31]
#[test]
fn a_member_waits_with_new_messages_until_the_servers_hear_what_is_done() {
    if !has_client() {
        return;
    }
    let program = built("kafka_refused", include_str!("refused/main.ast"));
    Server::during(Fault::Refuse, |server| {
        let output = Command::new(&program)
            .env("KAFKA_SERVERS", server.servers())
            .output()
            .unwrap();
        assert_eq!(text(&output.stdout), "sent\nErr(Stopped)\n");
        // Each message takes a tenth of a second, so in 4 seconds there would be 40.
        let first = server.first_done().unwrap();
        assert!(first < 30, "{first} messages were done that nobody knew of");
        assert_eq!(server.counts(), (45, Some(44), 1));
    });
}

// [PRG-31]
#[test]
fn a_member_without_partitions_leaves_its_group_as_well() {
    if !has_client() {
        return;
    }
    let program = built("kafka_idle", include_str!("idle/main.ast"));
    Server::during(Fault::Idle, |server| {
        let output = Command::new(&program)
            .env("KAFKA_SERVERS", server.servers())
            .output()
            .unwrap();
        assert_eq!(text(&output.stdout), "None\n");
        assert_eq!(server.counts(), (0, None, 1));
    });
}

// [PRG-31]
#[test]
fn a_group_whose_place_was_deleted_goes_on_with_the_first_message_that_is_kept() {
    if !has_client() {
        return;
    }
    let program = built("kafka_deleted", include_str!("deleted/main.ast"));
    Server::during(Fault::Deleted, |server| {
        let output = Command::new(&program)
            .env("KAFKA_SERVERS", server.servers())
            .output()
            .unwrap();
        assert_eq!(
            text(&output.stdout),
            "orders/0/2\norders/0/3\nErr(Stopped)\n"
        );
    });
}

// [PRG-31]
#[test]
fn servers_that_cannot_be_reached_are_a_failure_at_once() {
    if !has_client() {
        return;
    }
    let run = |servers: &str| {
        let output = asterion(&["run", "--target", "native", &scripted()], servers);
        assert!(!output.status.success());
        text(&output.stderr)
    };
    let refused = run("plaintext://127.0.0.1:1");
    assert!(refused.contains("no connection to Kafka: "), "{refused}");
    assert!(refused.contains("refused"), "{refused}");
    let wrong = run("https://127.0.0.1:1");
    assert!(wrong.contains("the servers cannot be read"), "{wrong}");
}

/// The executable of a program in a folder of its own.
fn built(name: &str, source: &str) -> PathBuf {
    let folder = folder::empty(name);
    folder::write(&folder.join("src/main.ast"), source);
    let folder_name = folder.to_str().unwrap();
    let output = asterion(&["build", "--target", "native", folder_name], "");
    assert!(output.status.success(), "{}", text(&output.stderr));
    folder.join("dist/main")
}

// [PRG-31]
#[test]
fn only_a_program_that_connects_gets_the_start_program_with_the_client() {
    let start = Path::new(env!("CARGO_BIN_EXE_asterion"));
    let starts_with = |program: &Path, name: &str| {
        folder::read(program).starts_with(&folder::read(&start.with_file_name(name)))
    };
    let in_memory = "fn main() -> Unit does Console {\n  \
                     let (_, sent) = kafka.in_memory([]) {\n    \
                     try kafka.send(kafka.text(\"orders\", \"tea\"))\n  }\n  \
                     Console.print_line(\"${sent.len()}\")\n}\n";
    let in_memory = format!("import std/kafka\n\n{in_memory}");
    assert!(starts_with(
        &built("kafka_in_memory", &in_memory),
        "asterion-start-plain"
    ));

    if !has_client() {
        return;
    }
    let client = built("kafka_client", include_str!("scripted/main.ast"));
    assert!(starts_with(&client, "asterion-start-kafka"));

    let both = "import std/kafka with Kafka, KafkaError\n\
                import std/database with DatabaseError\n\
                import std/postgres with Postgres\n\n\
                fn main() -> Unit does Kafka, Postgres, Fail[KafkaError], Fail[DatabaseError] {\n  \
                with kafka.connect(\"plaintext://127.0.0.1:1\")\n  \
                with postgres.connect(\"postgres://127.0.0.1:1/a\")\n  ()\n}\n";
    assert!(starts_with(
        &built("kafka_and_postgres", both),
        "asterion-start-kafka"
    ));
}

// [PRG-31]
#[test]
fn a_program_that_connects_says_that_the_client_is_missing() {
    let folder = folder::empty("kafka_missing");
    let alone = folder.join("asterion");
    fs::hard_link(env!("CARGO_BIN_EXE_asterion"), &alone).unwrap();
    let output = Command::new(&alone)
        .args(["run", "--target", "native", &scripted()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let shown = text(&output.stderr);
    let first = format!(
        "error: this program connects to Kafka, and the runtime library with the client of Kafka \
         is not installed: {}: ",
        folder.join("asterion-start-kafka").display()
    );
    assert!(shown.starts_with(&first), "{shown}");
    let last = "\n  `just runtime-kafka` in the repository of Asterion builds it\n";
    assert!(shown.ends_with(last), "{shown}");
}

// [PRG-31]
#[test]
fn a_program_that_connects_cannot_become_javascript() {
    let expected = "error[PKG-03]: `std/kafka` works only in native programs";
    for command in ["build", "run"] {
        let output = asterion(&[command, "--target", "browser", &scripted()], "");
        assert!(!output.status.success());
        assert!(text(&output.stderr).contains(expected), "{output:?}");
    }
}

/// A program that reads, and the lines that it prints.
struct Reader {
    process: Child,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Reader {
    fn start(program: &Path, servers: &str, run: &str) -> Reader {
        let mut process = Command::new(program)
            .args(["read", run])
            .env("KAFKA_SERVERS", servers)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(process.stdout.take().unwrap());
        let mut reader = Reader {
            process,
            lines: output.lines(),
        };
        assert_eq!(reader.next(), "reading");
        reader
    }

    /// Waits for the next line.
    fn next(&mut self) -> String {
        self.lines.next().unwrap().unwrap()
    }

    /// Asks the program to end, as Ctrl-C does, and gives the lines that it printed until then.
    fn stop(mut self) -> Vec<String> {
        let id = self.process.id().to_string();
        let asked = Command::new("kill").args(["-TERM", &id]).status().unwrap();
        assert!(asked.success());
        self.process.wait().unwrap();
        self.lines.map(Result::unwrap).collect()
    }
}

/// Checks that the orders of each customer came in order.
fn check_order(lines: &[String]) {
    let mut last: BTreeMap<&str, i32> = BTreeMap::new();
    for line in lines {
        let (customer, number) = line.split_once(' ').unwrap();
        let number: i32 = number.parse().unwrap();
        assert!(last.insert(customer, number) < Some(number), "{line}");
    }
}

// [PRG-31]
#[test]
fn members_share_the_messages_of_a_real_server_if_there_is_one() {
    let Some(servers) = env::var_os("ASTERION_TEST_KAFKA").filter(|_| has_client()) else {
        return;
    };
    let servers = servers.into_string().unwrap();
    let run = process::id().to_string();
    let program = built("kafka_real", include_str!("real/main.ast"));
    let mut first = Reader::start(&program, &servers, &run);
    let written = Command::new(&program)
        .args(["write", &run])
        .env("KAFKA_SERVERS", &servers)
        .status();
    assert!(written.unwrap().success());
    // The first member handles some orders, then the second one takes over the rest.
    let mut came: Vec<String> = (0..20).map(|_| first.next()).collect();
    let mut second = Reader::start(&program, &servers, &run);
    came.extend(first.stop());
    while came.len() < 200 {
        came.push(second.next());
    }
    // Both ended in order, so nothing came twice and nothing is missing.
    came.extend(second.stop());
    check_order(&came);
    assert_eq!(came.len(), 200);
}
