//! How work on messages ends (PRG-131, PRG-132), and what programs say about it (PRG-130), with the
//! server of the tests.

use std::io::{BufRead, BufReader, Lines, Read};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

use super::programs::{built, has_client, text};
use super::server::{Fault, Server};
use crate::program;

/// The program `stopping`, and the lines that it prints.
struct Running {
    process: Child,
    lines: Lines<BufReader<ChildStdout>>,
}

/// How a program ended.
struct Ended {
    signal: Option<i32>,
    lines: Vec<String>,
    said: String,
}

impl Running {
    /// Starts it with a function that takes so many milliseconds for a message.
    fn start(program: &Path, server: &Server, work: &str) -> Running {
        let mut process = Command::new(program)
            .env("KAFKA_SERVERS", server.servers())
            .env("WORK", work)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(process.stdout.take().unwrap());
        Running {
            process,
            lines: output.lines(),
        }
    }

    fn next(&mut self) -> String {
        self.lines.next().unwrap().unwrap()
    }

    /// Asks the program to stop, and waits for its end.
    fn stop(mut self) -> Ended {
        let id = self.process.id().to_string();
        let asked = Command::new("kill").args(["-TERM", &id]).status().unwrap();
        assert!(asked.success());
        let mut said = Vec::new();
        let mut errors = self.process.stderr.take().unwrap();
        errors.read_to_end(&mut said).unwrap();
        Ended {
            signal: self.process.wait().unwrap().signal(),
            lines: self.lines.map(Result::unwrap).collect(),
            said: text(&said),
        }
    }
}

// [PRG-05] [PRG-130] [PRG-131]
#[test]
fn a_program_that_is_asked_to_stop_ends_its_message_and_says_that_it_is_done() {
    if !has_client() {
        return;
    }
    let program = built("kafka_stopping", include_str!("stopping/main.ast"));
    Server::during(Fault::None, |server| {
        let mut running = Running::start(&program, server, "1500");
        assert_eq!(running.next(), "begin orders/0/0");
        let ended = running.stop();
        assert_eq!(ended.lines, ["end orders/0/0", "over after 1 s", "left"]);
        assert_eq!(ended.signal, Some(15));
        let expected = "WARNING kafka: a group has no position in a topic yet group=billing \
                        topic=orders messages=2 begins=\"with the oldest message\" next=\"if the \
                        group is not new, its name is wrong, or it did not read for so long that \
                        the servers forgot its position\"\nINFO kafka: some messages are still \
                        being handled, and the program stops after them group=billing messages=1 \
                        seconds=10\n";
        assert_eq!(program::without_times_of_entries(&ended.said), expected);
        // The second message never began.
        assert_eq!(server.counts(), (2, Some(1), 1));
    });
}

// [PRG-131]
#[test]
fn a_function_is_cut_off_when_its_partition_goes_and_it_does_not_end() {
    if !has_client() {
        return;
    }
    let program = built("kafka_cut_off", include_str!("stopping/main.ast"));
    Server::during(Fault::Move, |server| {
        let mut running = Running::start(&program, server, "3600000");
        assert_eq!(running.next(), "begin orders/0/0");
        let over = running.next();
        let time = over
            .strip_prefix("over after ")
            .and_then(|rest| rest.strip_suffix(" s"));
        let time: u32 = time.unwrap().parse().unwrap();
        assert!((10..14).contains(&time), "it was cut off after {time} s");
        // The program goes on without the partition.
        let ended = running.stop();
        assert_eq!(ended.lines, ["left"]);
        let cut_off = "WARNING kafka: the block for a message was cut off group=billing message=orders/0/0 \
                       reason=\"its partition goes to another member, and it did not end within 10 seconds\"";
        assert!(ended.said.contains(cut_off), "{}", ended.said);
        assert_eq!(server.counts(), (2, None, 1));
    });
}

// [PRG-132]
#[test]
fn a_message_that_comes_again_waits_and_nothing_overtakes_it() {
    if !has_client() {
        return;
    }
    let program = built("kafka_again", include_str!("again/main.ast"));
    Server::during(Fault::None, |server| {
        let output = Command::new(&program)
            .env("KAFKA_SERVERS", server.servers())
            .output()
            .unwrap();
        // It waits for 0.1, 0.2, 0.4, 0.8, and 1.6 seconds, and the time runs since both were sent.
        let shown = text(&output.stdout);
        let lines: Vec<&str> = shown.lines().collect();
        let (early, late) = lines.split_at(lines.len().saturating_sub(2));
        assert!((4..=5).contains(&early.len()), "{shown}");
        assert!(
            early.iter().all(|line| *line == "orders/0/0 early"),
            "{shown}"
        );
        assert_eq!(late, ["orders/0/0 late", "orders/0/1 late"]);
        assert_eq!(server.counts(), (2, Some(2), 1));
    });
}

// [PRG-133]
#[test]
fn each_certificate_that_cannot_be_used_has_its_own_failure() {
    if !has_client() {
        return;
    }
    let program = built("kafka_certificates", include_str!("certificates/main.ast"));
    let certificates =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/conformance/certificates");
    let output = Command::new(&program)
        .env("CERTIFICATES", &certificates)
        .env("SSL_CERT_FILE", certificates.join("root.pem"))
        .output()
        .unwrap();
    let expected = "expired: no connection to Kafka: localhost:PORT: its certificate has expired: \
                    it needs a new one\n\
                    stranger: no connection to Kafka: localhost:PORT: its certificate is not \
                    signed by anybody that this machine trusts: set `SSL_CERT_FILE` to a file with \
                    the root certificate\n\
                    stranger: no connection to Kafka: localhost:PORT: its certificate is not \
                    signed by anybody that this machine trusts: set `SSL_CERT_FILE` to a file with \
                    the root certificate\n\
                    localhost: no connection to Kafka: 127.0.0.1:PORT: its certificate is for \
                    another name: use a name in the certificate as the address, or give the server \
                    a certificate with this name\n\
                    localhost: no connection to Kafka: 127.0.0.1:PORT: its certificate is for \
                    another name: use a name in the certificate as the address, or give the server \
                    a certificate with this name\n\
                    stranger: no connection to Kafka: the file `no such file.pem` with the roots \
                    cannot be read: No such file or directory (os error 2)\n";
    assert_eq!(text(&output.stdout), expected, "{}", text(&output.stderr));
}
