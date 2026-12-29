//! What `kafka.logged` and `kafka.measured` cost a program. No simulation shows it, because the tasks of
//! one never run at the same time.

use std::process::Command;

use super::programs::{built, has_client, text};
use super::server::{Fault, Server};

/// Five messages at once, each of which the server keeps after half a second.
const FIVE: &str = r#"import std/async with Async
import std/system/env with Env
import std/observe/log
import std/observe/metrics
import std/net/kafka
import std/time with Clock, duration

fn main() {
  with log.to_standard_error(least: Error)
  with metrics.in_memory
  with kafka.connect(Env.variable("KAFKA_SERVERS")?)?
  with kafka.logged
  with kafka.measured
  let start = Clock.elapsed()
  async.scope(fn(scope) {
    for number in 0..5 { scope.spawn { kafka.send(kafka.text("orders", "${number}"))? } }
  })?
  print_line("${Clock.elapsed() - start < duration"2s"}")
}
"#;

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
