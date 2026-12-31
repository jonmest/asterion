//! Programs that use a real server of Kafka. They run only when `ASTERION_TEST_KAFKA` holds its address,
//! such as `plaintext://127.0.0.1:9092`, and it has a topic `asterion-test` with several partitions. Two of
//! them need other topics, which have three partitions and no messages, as `with-servers.sh` makes them:
//! they leave out a server on which these are not empty.
//! `KAFKA_USER` and `KAFKA_PASSWORD` are for a login with SCRAM-SHA-256. `just check-kafka-servers` starts
//! some servers and runs these tests with each.

use std::collections::BTreeMap;
use std::env;
use std::io::{BufRead, BufReader, Lines};
use std::path::PathBuf;
use std::process::{self, Child, ChildStdout, Command, Stdio};

use super::programs::{built, has_client, text};

/// The program of these tests and the servers that it uses, if there are some.
struct Real {
    program: PathBuf,
    servers: String,
}

impl Real {
    /// Builds the program in a folder with this name.
    fn find(name: &str) -> Option<Real> {
        let servers = env::var_os("ASTERION_TEST_KAFKA").filter(|_| has_client())?;
        Some(Real {
            program: built(name, include_str!("real/main.ast")),
            servers: servers.into_string().unwrap(),
        })
    }

    /// Sends 20 orders of each of 10 customers.
    fn write(&self, run: &str) {
        let written = Command::new(&self.program)
            .args(["write", run])
            .env("KAFKA_SERVERS", &self.servers)
            .status();
        assert!(written.unwrap().success());
    }

    /// Starts a member of the group of a run, which reads its orders, or holds on to them.
    fn start(&self, kind: &str, run: &str) -> Reader {
        let mut process = Command::new(&self.program)
            .args([kind, run])
            .env("KAFKA_SERVERS", &self.servers)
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
}

/// A program that reads, and the lines that it prints.
struct Reader {
    process: Child,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Reader {
    /// Waits for the next line.
    fn next(&mut self) -> String {
        self.lines.next().unwrap().unwrap()
    }

    /// Asks the program to end, as Ctrl-C does.
    fn ask_to_stop(&self) {
        let id = self.process.id().to_string();
        let asked = Command::new("kill").args(["-TERM", &id]).status().unwrap();
        assert!(asked.success());
    }

    /// Asks the program to end, and gives the lines that it printed until then.
    fn stop(mut self) -> Vec<String> {
        self.ask_to_stop();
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
    let Some(real) = Real::find("kafka_real") else {
        return;
    };
    let run = process::id().to_string();
    let mut first = real.start("read", &run);
    real.write(&run);
    // The first member handles some orders, then the second one takes over the rest.
    let mut came: Vec<String> = (0..20).map(|_| first.next()).collect();
    let mut second = real.start("read", &run);
    came.extend(first.stop());
    while came.len() < 200 {
        came.push(second.next());
    }
    // Both ended in order, so nothing came twice and nothing is missing.
    came.extend(second.stop());
    check_order(&came);
    assert_eq!(came.len(), 200);
}

// [PRG-131]
#[test]
fn another_member_gets_a_message_whose_function_does_not_end() {
    let Some(real) = Real::find("kafka_real_held") else {
        return;
    };
    let run = format!("{}-held", process::id());
    real.write(&run);
    let mut first = real.start("hold", &run);
    // The orders are in two partitions at least, and the first member holds on to all of them.
    let held = [first.next(), first.next()];
    let mut second = real.start("hold", &run);
    let moved = second.next();
    // The first member goes on with the partitions that it keeps, and holds none of the others.
    first.ask_to_stop();
    second.ask_to_stop();
    // Neither can end its message, so a second request ends them at once.
    let first = first.stop();
    second.stop();
    let mut held = held.iter().chain(&first);
    assert!(
        held.any(|line| *line == moved),
        "{moved} was in work before"
    );
}

/// A group that is new reads a message that is wrong, and prints what the log has when the connection is closed.
const SAID: &str = r#"import std/async (Async)
import std/encoding (DecodeError)
import std/net/kafka (KafkaClient, KafkaError)
import std/observe/log (Field, Log)
import std/system/env (Env)
import std/system/random (Random)
import std/time (Clock)

fn read(servers: String, run: String) -> Unit
  does KafkaClient, Async, Clock, Log, Random, Fail[KafkaError], Fail[DecodeError], Fail[String]
{
  with kafka.client(servers)?
  // The other tests read this topic too, so it is an order like theirs.
  let order = "{\"run\":\"${run}\",\"customer\":0,\"number\":0}"
  kafka.send(kafka.text("asterion-test", order))?
  with received = kafka.consume("asterion-test-${run}", ["asterion-test"])?
  if String.from_bytes(received.content()?) == Some(order) { Fail.raise("this is no order") }
}

fn main() {
  let [run] = Env.arguments() else { panic("the name of a run") }
  let servers = Env.variable("KAFKA_SERVERS")?
  let (ended, entries) = log.collected(fn() {
    let ended: Result[Unit, String] = read(servers, run)?
    ended
  })?
  print_line("${ended.is_err()}")
  for entry in entries {
    let is_known = fn(field: Field) ["group", "topic", "reason"].contains(field.name())
    let fields = entry.fields.filter(is_known).map(fn(field) "${field.debug()}")
    print_line("${entry.level} ${entry.message} ${fields.join(" ")}")
  }
}
"#;

// [PRG-130], [PRG-232], [PRG-299]
#[test]
fn the_log_has_what_happened_with_a_real_server_until_the_connection_is_closed() {
    let servers = env::var_os("ASTERION_TEST_KAFKA").filter(|_| has_client());
    let Some(servers) = servers else {
        return;
    };
    let run = format!("{}-said", process::id());
    let output = Command::new(built("kafka_real_said", SAID))
        .arg(&run)
        .env("KAFKA_SERVERS", servers)
        .output()
        .unwrap();
    assert_eq!(text(&output.stderr), "");
    let group = format!("group=asterion-test-{run} topic=asterion-test");
    let printed = text(&output.stdout);
    for line in [
        "true".to_owned(),
        format!("warning kafka: a group has no position in a topic yet {group}"),
        format!(
            "error kafka: `consume` ends, because a message failed {group} reason=\"this is no order\""
        ),
    ] {
        assert!(printed.lines().any(|printed| printed == line), "{printed}");
    }
}

/// Runs a program with topics that nobody used before, and gives what it printed.
fn printed(name: &str, source: &str, arguments: &[&str]) -> Option<String> {
    let servers = env::var_os("ASTERION_TEST_KAFKA").filter(|_| has_client())?;
    env::var_os("ASTERION_TEST_KAFKA_IS_NEW")?;
    let output = Command::new(built(name, source))
        .args(arguments)
        .env("KAFKA_SERVERS", servers)
        .output()
        .unwrap();
    let printed = text(&output.stdout);
    assert!(output.status.success(), "{printed}{}", text(&output.stderr));
    Some(printed)
}

// [PRG-234]
#[test]
fn topics_in_memory_act_as_a_real_server_does() {
    let source = include_str!("both/main.ast");
    let Some(real) = printed("kafka_both", source, &["server"]) else {
        return;
    };
    let memory = printed("kafka_both_memory", source, &["memory"]).unwrap();
    assert!(memory.lines().count() > 60, "{memory}");
    assert_eq!(memory, real);
}

// [PRG-31]
#[test]
fn ten_programs_do_what_people_want() {
    let Some(printed) = printed("kafka_ten", include_str!("ten/main.ast"), &[]) else {
        return;
    };
    assert_eq!(printed, include_str!("ten/expected.txt"));
}
