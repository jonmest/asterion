//! What `std/net/http/observed` costs a program. No simulation shows it, because the tasks of one never
//! run at the same time.

use std::fs;
use std::process::Command;

use crate::files::folder;

/// Ten requests at once to a service that takes half a second for each, where both sides look at what
/// they do. Five of them write their bodies in parts.
const TEN: &str = r#"import std/async with Async
import std/net/http with Client, Http, HttpError, HttpServer, Request, Route
import std/net/http/observed
import std/observe/log with Log
import std/observe/metrics with Metrics
import std/observe/trace with Trace
import std/system/random with Random
import std/time with Clock, duration

effect App = Async, Clock, Log, Metrics, Random, Trace

fn service() -> Array[Route[App]] {
  let slow = fn(_: Request) {
    Async.sleep(duration"500ms")
    http.text("done")
  }

  [Route.get("/slow", slow), Route.post("/slow", slow)]
  |> Route.around_all(fn(request, next) {
    with observed.traced(request)
    with observed.logged(request)?
    with observed.measured(request)?
    next()?
  })
}

/// Asks for all of them, and says whether that took as long as one.
fn ask(url: String) -> Unit does App, Http, Console, Fail[HttpError] {
  with observed.calls_traced
  with observed.calls_measured

  let start = Clock.elapsed()
  async.scope(fn(scope) {
    for _ in 0..5 {
      scope.spawn { let _ = Http.get("${url}/slow")? }
      scope.spawn {
        let _ = Client.new(url).send_stream(Request.new(Post, "/slow"), fn(body) {
          body.write_text("tea")?
        })?
      }
    }
  })?

  print_line("${Clock.elapsed() - start < duration"1500ms"}")
}

fn main() {
  with log.to_standard_error(least: Error)
  let ((), spans) = trace.collected {
    with metrics.in_memory
    let address = "127.0.0.1:0"
    http.served(fn() HttpServer.serve(address, service())?, fn(url) ask(url)?)?
    let counts = Metrics.text().split("\n").filter(
      fn(line) line.starts_with("http_client_request_duration_seconds_count"),
    )
    print_line(counts.map(fn(line) line.split(" ").last().unwrap_or("")).join(" "))
  }?

  print_line("${spans.count(fn(span) span.name == "GET" && span.kind == Client)}")
}
"#;

// [PRG-174], [EFF-33]
#[test]
fn requests_that_somebody_looks_at_run_at_the_same_time() {
    let folder = folder::empty("web_observed");
    fs::write(folder.join("src/main.ast"), TEN).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", folder.to_str().unwrap()])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "true\n5 5\n5\n", "{said}");
}
