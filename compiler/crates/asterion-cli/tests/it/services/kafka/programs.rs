//! Programs that use Kafka (PRG-31), on the native target. A server of the tests speaks the
//! protocol, so they need no Kafka. Those that run a program need the start program with the client
//! of Kafka next to `asterion`, which `just runtime-kafka` builds. Without it they pass and do
//! nothing, and the last lines of `just test` say so.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use super::server::{Fault, Server};
use crate::files::folder;
use crate::program;

/// Whether the start program with the client of Kafka is there. `just test` prints the answer.
pub(super) fn has_client() -> bool {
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

pub(super) fn text(bytes: &[u8]) -> String {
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
        let unreadable = "line 1, column 1: ";
        let printed = text(&output.stdout);
        let lines: Vec<&str> = printed
            .lines()
            .map(|line| line.strip_prefix(unreadable).map_or(line, |_| unreadable))
            .collect();
        let expected = [
            "sent",
            "orders/0/0 ada new",
            "Order { id: 7 }",
            "orders/0/1 bob none",
            unreadable,
            "Err(\"stopped\")",
            "orders/0/1 bob none",
            unreadable,
            "orders/0/2  none",
            "Order { id: 9 }",
            "Err(\"stopped\")",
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
            let expected = "failed: the message orders/0/1 cannot be read: ";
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
        assert_eq!(text(&output.stdout), "sent\n");
        assert!(text(&output.stderr).ends_with("error: stopped\n"));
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
        assert_eq!(text(&output.stdout), "orders/0/2\norders/0/3\n");
        assert!(text(&output.stderr).ends_with("error: stopped\n"));
    });
}

// [PRG-31] [PRG-133]
#[test]
fn servers_that_cannot_be_reached_are_a_failure_when_the_time_is_up() {
    if !has_client() {
        return;
    }
    let program = built("kafka_connecting", include_str!("connecting/main.ast"));
    let run = |servers: &str| {
        let output = Command::new(&program)
            .env("KAFKA_SERVERS", servers)
            .output()
            .unwrap();
        assert!(!output.status.success());
        text(&output.stderr)
    };
    let refused = run("plaintext://127.0.0.1:1");
    let why = "127.0.0.1:1: connection refused, because nothing listens there";
    let expected = format!(
        "WARNING kafka: no server answers yet reason=\"{why}\" next=\"they are tried for 1 second more\"\n\
         error: no connection to Kafka: {why}\n"
    );
    assert_eq!(program::without_times_of_entries(&refused), expected);
    let wrong = run("https://127.0.0.1:1");
    assert!(wrong.contains("the servers cannot be read"), "{wrong}");
    let secret = run("ada:secret@127.0.0.1:1");
    assert!(
        secret.contains("`login`") && !secret.contains("secret"),
        "{secret}"
    );
}

/// The executable of a program in a folder of its own.
pub(super) fn built(name: &str, source: &str) -> PathBuf {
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
    let in_memory = "import std/net/kafka\n\
                     import std/observe/log\n\n\
                     fn main() {\n  \
                     with log.ignored\n  \
                     let (_, sent) = kafka.collected {\n    \
                     kafka.send(kafka.text(\"orders\", \"tea\"))?\n  }?\n  \
                     print_line(\"${sent.len()}\")\n}\n";
    assert!(starts_with(
        &built("kafka_in_memory", in_memory),
        "asterion-start-plain"
    ));

    if !has_client() {
        return;
    }
    let client = built("kafka_client", include_str!("scripted/main.ast"));
    assert!(starts_with(&client, "asterion-start-kafka"));

    let both = "import std/net/kafka\n\
                import std/database/postgres\n\
                import std/observe/log\n\n\
                fn main() {\n  \
                with log.to_standard_error(least: Warning)\n  \
                with kafka.client(\"plaintext://127.0.0.1:1\")?\n  \
                with postgres.database(\"postgres://127.0.0.1:1/a\")?\n  ()\n}\n";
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
    let last = "\n  `install.sh` of a release puts it next to `asterion`, and `just runtime-kafka` builds \
                it in the repository of Asterion\n";
    assert!(shown.ends_with(last), "{shown}");
}

// [PRG-31]
#[test]
fn a_program_that_connects_cannot_become_javascript() {
    let expected = "error[PKG-03]: `std/net/kafka` works only in native programs";
    for command in ["build", "run"] {
        let output = asterion(&[command, "--target", "browser", &scripted()], "");
        assert!(!output.status.success());
        assert!(text(&output.stderr).contains(expected), "{output:?}");
    }
}
