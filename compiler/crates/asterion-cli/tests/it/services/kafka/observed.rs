//! What the log of `kafka.client` and `kafka.measured` cost a program. No simulation shows it, because the tasks of
//! one never run at the same time.

use std::process::Command;

use super::programs::{built, has_client, text};
use super::server::{Fault, Server};

/// Five messages at once, each of which the server keeps after half a second.
const FIVE: &str = r#"import std/async (Async)
import std/system/env (Env)
import std/observe/log
import std/observe/metrics
import std/net/kafka
import std/time (Clock, duration)

fn main() {
  with log.to_standard_error(least: Error)
  with metrics.in_memory
  with kafka.client(Env.variable("KAFKA_SERVERS")?)?
  with kafka.measured
  let start = Clock.elapsed()
  async.scope(fn(scope) {
    for number in 0..5 { scope.spawn { kafka.send(kafka.text("orders", "${number}"))? } }
  })?
  print_line("${Clock.elapsed() - start < duration"2s"}")
}
"#;

/// Reads two messages with a log that takes a second for each entry, and prints both in the order in which they happen.
const SLOW_LOG: &str = r#"import std/async (Async)
import std/net/kafka (KafkaClient, KafkaError)
import std/observe/log (Log)
import std/system/env (Env)
import std/system/random (Random)
import std/time (Clock, duration)

fn read(servers: String) -> Unit
  does KafkaClient, Async, Clock, Console, Log, Random, Fail[KafkaError], Fail[String]
{
  with kafka.client(servers)?
  kafka.send_all([kafka.text("orders", "tea"), kafka.text("orders", "milk")])?
  with received = kafka.consume("billing", ["orders"])?
  print_line("read ${received.place}")
  if received.place.offset == 1 { Fail.raise("stopped") }
}

fn main() {
  let servers = Env.variable("KAFKA_SERVERS")?
  handle {
    let ended = attempt {
      let stopped: Result[Unit, String] = read(servers)?
      stopped
    }
    print_line("ended: ${ended.debug()}")
  } {
    Log.write(entry) => {
      Async.sleep(duration"1s")
      print_line("written ${entry.message}")
      resume(())
    }
  }
}
"#;

// [PRG-299], [PRG-130]
#[test]
fn a_slow_log_holds_up_no_message_and_gets_every_entry_before_the_end() {
    if !has_client() {
        return;
    }
    let program = built("kafka_slow_log", SLOW_LOG);
    Server::during(Fault::None, |server| {
        let output = Command::new(&program)
            .env("KAFKA_SERVERS", server.servers())
            .output()
            .unwrap();
        assert_eq!(text(&output.stderr), "");
        assert_eq!(
            text(&output.stdout),
            "read orders/0/0\n\
             read orders/0/1\n\
             written kafka: a group has no position in a topic yet\n\
             written kafka: `consume` ends, because a message failed\n\
             ended: Ok(Err(\"stopped\"))\n"
        );
    });
}

// [PRG-233], [EFF-33]
#[test]
fn messages_that_somebody_counts_are_sent_at_the_same_time() {
    if !has_client() {
        return;
    }
    let program = built("kafka_observed", FIVE);
    Server::during(Fault::Slow, |server| {
        let output = Command::new(&program)
            .env("KAFKA_SERVERS", server.servers())
            .output()
            .unwrap();
        assert_eq!(text(&output.stdout), "true\n", "{}", text(&output.stderr));
        assert_eq!(server.counts().0, 5);
    });
}
