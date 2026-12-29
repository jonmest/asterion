//! What `std/database/observed` costs a program. No simulation shows it, because the tasks of one
//! never run at the same time.

use super::programs::ran;
use super::server::Server;

/// Five statements at once, each of which the client stops after half a second.
const FIVE: &str = r#"import std/async with Async
import std/database with Database, sql
import std/database/observed
import std/database/postgres
import std/system/env with Env
import std/observe/log
import std/observe/metrics
import std/observe/trace
import std/time with Clock, duration

fn main() {
  with log.to_standard_error(least: Error, style: JsonLines)
  with trace.ignored
  with metrics.in_memory
  let url = Env.variable("DATABASE_URL")?
  with postgres.connect(url, connections: 5, within: duration"500ms")?
  with observed.traced
  with observed.measured
  with observed.logged
  let start = Clock.elapsed()
  async.scope(fn(scope) {
    for _ in 0..5 { scope.spawn { let _ = Database.execute(sql"select sleep") } }
  })
  print_line("${Clock.elapsed() - start < duration"1500ms"}")
}
"#;

// [PRG-223], [EFF-33]
#[test]
fn statements_that_somebody_looks_at_run_at_the_same_time() {
    Server::during(|server| {
        assert_eq!(ran("postgres_observed", FIVE, &server.url()), "true\n");
    });
}
