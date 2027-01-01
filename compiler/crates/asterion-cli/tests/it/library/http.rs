//! What the client of `std/net/http` does with a body that is packed.

use std::process::Command;

use crate::files::folder;

/// A server whose answers are packed, and two requests, of which the second wants them as they are.
const AS_IT_CAME: &str = r#"import std/encoding/compress
import std/net/http (Header, Request, Response, Route)
import std/observe/log

fn main() {
  with log.to_standard_error(least: Warning)
  let small = compress.pack(Gzip, "tea".to_bytes())
  let packed = fn(_) {
    let headers = [Header { name: "content-encoding", value: "gzip" }]
    Response { status: 200, headers, body: small, url: "", cause: None, named: None }
  }
  with url = http.served(fn() http.serve("127.0.0.1:0", http.routed([Route.get("/", packed)]))?)?
  let request = Request.new(Get, url)
  print_line(http.send(request)?.read_text()?)
  let plain = http.send(request.with_header("Accept-Encoding", "identity"))?
  print_line("${plain.body == small} ${plain.header("content-encoding").debug()}")
}
"#;

// [PRG-16]
#[test]
fn a_request_for_no_encoding_gets_the_bytes_as_they_are_kept() {
    let folder = folder::empty("http_as_it_came");
    folder::write(&folder.join("src/main.ast"), AS_IT_CAME);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let problem = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{problem}");
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "tea\ntrue Some(\"gzip\")\n");
}

/// A service as it runs while it is developed, with a provider in memory, and a client that has a network. Its answer
/// in parts comes whole. Then the same service where somebody put `http.without_server` around it.
const PRETENDED: &str = r#"import std/async (Async)
import std/net/http (Http, HttpError, HttpServer, HttpStream, Route)
import std/observe/log (Log)
import std/system/random (Random)
import std/time (Clock)
import std/web/oauth/pretend

fn serve() -> Unit does HttpServer, HttpStream, Async, Log, Fail[HttpError] {
  let numbers: Route[HttpStream] = Route.get("/", fn(_) {
    http.stream_answer("text/plain", fn(out) for one in 1..=3 { out.write_text("${one}") })
  })
  http.serve("127.0.0.1:0", http.routed([numbers]))?
}

fn answer(serve: kept fn() -> Unit does (HttpServer, HttpStream, Async, Clock, Log, Random, Fail[HttpError])) -> String
  does (HttpServer, HttpStream, Http, Async, Clock, Log, Random, Fail[HttpError])
{
  with url = http.served(serve)?
  match http.get(url) {
    Ok(answer) => answer.read_text().unwrap_or("no text")
    Err(error) => error.status().debug()
  }
}

fn main() {
  with log.to_standard_error(least: Warning)
  print_line(answer(fn() pretend.oauth([], body: serve)?)?)
  print_line(answer(fn() http.without_server(serve)?)?)
}
"#;

// [PRG-284], [PRG-61]
#[test]
fn a_pretended_provider_can_stand_around_a_real_server() {
    let folder = folder::empty("http_pretended");
    folder::write(&folder.join("src/main.ast"), PRETENDED);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let problem = String::from_utf8_lossy(&output.stderr);
    // The handler is around all requests, so its panic ends the program.
    assert_eq!(output.status.code(), Some(101), "{problem}");
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "123\n", "{problem}");
    assert!(
        problem.contains("`http.without_server` cannot be around a server"),
        "{problem}"
    );
}

/// A server for one connection, and two requests at the same time, of which the second waits for the first.
const FULL: &str = r#"import std/async (Async)
import std/net/http (Route)
import std/observe/log
import std/time (Duration)

fn main() {
  with log.to_standard_error(least: Warning)
  let slow = fn(_) {
    Async.sleep(Duration.millis(300))
    http.empty()
  }
  with url = http.served(fn() http.serve("127.0.0.1:0", http.routed([Route.get("/", slow)]), most: 1)?)?
  let answers = async.map([1, 2], parallel: 2, change: fn(_) http.get(url)?.status)?
  print_line(answers.debug())
}
"#;

// [PRG-182]
#[test]
fn a_server_with_no_room_for_more_connections_says_so_once() {
    let folder = folder::empty("http_full");
    folder::write(&folder.join("src/main.ast"), FULL);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "[204, 204]\n");
    let full = "as many connections are open as `most` of the server allows";
    assert_eq!(said.matches(full).count(), 1, "{said}");
    assert_eq!(said.matches("\"most\":1").count(), 1, "{said}");
}

/// A service whose log is JSON, in which a request panics, two others need the only place, and `main` panics.
const NOTES: &str = r#"import std/async (Async)
import std/net/http (Route)
import std/observe/log
import std/time (Duration)

fn main() {
  with log.to_standard_error(style: JsonLines)
  log.info("starts")
  let items = [1].filter(fn(item) item > 1)
  let routes = [
    Route.get("/panic", fn(_) http.text("${items[0]}")),
    Route.get("/slow", fn(_) {
      Async.sleep(Duration.millis(300))
      http.empty()
    }),
  ]
  with url = http.served(fn() http.serve("127.0.0.1:0", http.routed(routes), most: 1)?)?
  let _ = http.get("${url}/panic")
  let _ = async.map([1, 2], parallel: 2, change: fn(_) http.get("${url}/slow").is_ok())
  panic("over\n\"and\" out")
}
"#;

// [PRG-172]
#[test]
fn what_the_library_says_is_json_in_a_log_that_is_json() {
    let folder = folder::empty("http_notes");
    folder::write(&folder.join("src/main.ast"), NOTES);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let said = String::from_utf8(output.stderr).unwrap();
    let entries = said.lines().map(|line| {
        let entry: serde_json::Value = serde_json::from_str(line).expect(line);
        assert!(line.starts_with("{\"time\":\"20"), "{line}");
        assert!(entry["fields"].is_object(), "{line}");
        let text = |name: &str| entry[name].as_str().expect(line).to_owned();
        (text("level"), text("message"))
    });
    // The server ends while the program does, and its last entry can come before the panic or after it.
    let entries: Vec<_> = entries
        .filter(|(_, message)| message != "listens no more")
        .collect();
    let starts = [
        ("info", "starts"),
        ("info", "listens"),
        ("error", "request panicked"),
        ("warning", "as many connections are open as `most`"),
        ("error", "panic: over\n\"and\" out\n  src/main.ast:20 in "),
    ];
    assert_eq!(entries.len(), starts.len(), "{said}");
    for ((level, message), (wanted, start)) in entries.iter().zip(starts) {
        assert_eq!(level, wanted, "{said}");
        assert!(message.starts_with(start), "{message}\n{start}");
    }
}

/// A server of HTTP and one of gRPC, whose log says when they listen and with which address.
const LISTENS: &str = r#"import std/net/grpc
import std/net/grpc/health
import std/net/http (Route)
import std/observe/log
import std/async
import std/time (Duration)

fn main() {
  let (_, entries) = log.collected {
    with url = http.served(fn() http.serve("0.0.0.0:1", http.routed([Route.get("/", fn(_) http.empty())]))?)?
    let _ = http.get(url)
    let _ = async.timeout(Duration.millis(100)) {
      grpc.serve("127.0.0.1:0", health.with_health([]))?
    }?
  }?
  for entry in entries { print_line("${entry.message} ${entry.fields[0].debug().contains("127.0.0.1:")}") }
}
"#;

// [PRG-174]
#[test]
fn the_log_says_when_a_server_listens_and_when_it_stops() {
    let folder = folder::empty("http_listens");
    folder::write(&folder.join("src/main.ast"), LISTENS);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "listens true\nlistens true\nlistens no more true\nlistens no more true\n",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Settings that mean "without" to somebody who is not asked: no time for a request, and certificates of clients for
/// servers that nobody shows one to.
const NOTHING: &str = r#"import std/async (Async)
import std/net/grpc (Status)
import std/net/http (Client, HttpError, Route)
import std/observe/log
import std/time (Duration)

fn main() {
  with log.to_standard_error(least: Warning)
  let slow = fn(_) {
    Async.sleep(Duration.seconds(3))
    http.empty()
  }
  with url = http.served(fn() http.serve("127.0.0.1:0", http.routed([Route.get("/", slow)]))?)?
  for within in [Duration.zero(), Duration.micros(1)] {
    print_line(Client.new(url, within:).get("/").err().map(fn(error) error.problem).debug())
  }

  let secret: Result[Unit, HttpError] =
    http.serve("127.0.0.1:0", http.routed([]), clients: Required("roots.pem"))
  print_line(secret.err().map(fn(error) error.problem).debug())
  let calls: Result[Unit, Status] = grpc.serve("127.0.0.1:0", [], clients: Optional("roots.pem"))
  print_line(calls.err().map(fn(status) (status.code, status.message)).debug())
}
"#;

// [PRG-186], [PRG-182], [PRG-75]
#[test]
fn a_setting_that_is_nothing_does_not_mean_without() {
    let folder = folder::empty("http_nothing");
    folder::write(&folder.join("src/main.ast"), NOTHING);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    let reason = "`clients` asks for certificates, which works only with `tls`: add `tls`, or \
                  leave out `clients`";
    let expected = format!(
        "Some(TimedOut)\nSome(TimedOut)\nSome(Other(\"{reason}\"))\nSome((InvalidArgument, \"{reason}\"))\n"
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
}
