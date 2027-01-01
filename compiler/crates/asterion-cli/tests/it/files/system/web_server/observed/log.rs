//! What the servers of a program say goes into its log and nowhere else (PRG-299): a log that is slow, that fails, or
//! that uses the network itself, and the end of a program.

use std::fs;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Output, Stdio};

use crate::files::folder;
use crate::files::system::web_server::basics::{Client, Server};
use crate::program;

fn ran(name: &str, source: &str) -> Output {
    let folder = folder::empty(name);
    fs::write(folder.join("src/main.ast"), source).unwrap();
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// What a program prints that has to end well and to write nothing to the standard error.
fn printed(name: &str, source: &str) -> String {
    let output = ran(name, source);
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

/// Twenty requests at once fail, and a log takes 50 ms for each entry.
const SLOW: &str = r#"import std/async (Async)
import std/net/http (Route)
import std/observe/log (Log)
import std/time (Clock, duration)

fn main() {
  let mut written: Array[String] = []
  let routes = [Route.get("/", fn(_) Fail.raise("the disk is full"))]
  handle {
    let start = Clock.elapsed()
    with url = http.served(fn() http.serve("127.0.0.1:0", http.routed(routes))?)?
    let numbers = Array.repeat(1, 20)
    let answers = async.map(numbers, parallel: 20, change: fn(_) http.get(url).is_err())
    assert(answers.all(fn(is_refused) is_refused))
    print_line("nobody waited: ${Clock.elapsed() - start < duration"700ms"}")
  } {
    Log.write(entry) => {
      Async.sleep(duration"50ms")
      written = written.push(entry.message)
    }
  }

  let failed = written.count(fn(message) message == "request failed")
  print_line("${written.first().debug()} ${failed} ${written.last().debug()}")
}
"#;

// [PRG-299]
#[test]
fn nobody_waits_for_a_log_that_is_slow_and_it_gets_everything_until_the_end() {
    assert_eq!(
        printed("web_log_slow", SLOW),
        "nobody waited: true\nSome(\"listens\") 20 Some(\"listens no more\")\n"
    );
}

/// A log that sends each entry to another server, whose own log is the one around it.
const SENT: &str = r#"import std/net/http (Http, Request, Route)
import std/observe/log (Log)

fn sent[T, E](collector: String, body: fn() -> T does (Log, E)) -> T does Http, E {
  handle body() {
    Log.write(entry) => {
      let asked = Request.new(Post, collector).with_body(entry.message.to_bytes(), "text/plain")
      let _ = http.send(asked)
    }
  }
}

fn main() {
  let failing = [Route.get("/", fn(_) Fail.raise("the disk is full"))]
  let collecting = [Route.post("/", fn(request) {
    print_line("collected: ${request.read_text()?}")
    // Its own failure goes to the log around it, and not to itself.
    Fail.raise("the collector is full")
  })]

  let (_, around) = log.collected {
    with collector = http.served(fn() http.serve("127.0.0.1:0", http.routed(collecting))?)?
    with sent("${collector}/")
    with url = http.served(fn() http.serve("127.0.0.1:0", http.routed(failing))?)?
    let _ = http.get(url)
  }?
  for entry in around { print_line("around: ${entry.message}") }
}
"#;

// [PRG-299]
#[test]
fn a_log_that_uses_the_network_does_not_call_itself() {
    let failed = "around: request failed\n".repeat(3);
    assert_eq!(
        printed("web_log_sent", SENT),
        format!(
            "collected: listens\ncollected: request failed\ncollected: listens no more\n\
             around: listens\n{failed}around: listens no more\n"
        )
    );
}

/// A log that fails, as one that cannot write.
const FAILING: &str = r#"import std/net/http (Route)
import std/observe/log (Log)

fn logged[T, E](body: fn() -> T does (Log, E)) -> T does Fail[String], E {
  handle body() {
    Log.write(entry) => stop Fail.raise("no room for: ${entry.message}")
  }
}

fn main() {
  with logged?
  http.serve("127.0.0.1:0", http.routed([Route.get("/", fn(_) http.empty())]))?
}
"#;

// [PRG-299]
#[test]
fn a_log_that_fails_ends_the_program_and_nothing_waits_for_it() {
    let output = ran("web_log_failing", FAILING);
    let said = String::from_utf8_lossy(&output.stderr);
    let start = "panic: a handler of `Log` ended its `handle` with `stop` at the entry `listens`, and it has to \
                 answer\n";
    assert!(said.starts_with(start), "{said}");
    assert_eq!(output.status.code(), Some(101), "{said}");
}

/// Asks a program to stop, and gives the signal that it ended by and what its log has, without the times.
fn asked_to_stop(server: Server) -> (Option<i32>, String) {
    let asked = Command::new("kill")
        .args(["-TERM", &server.id().to_string()])
        .status();
    assert!(asked.unwrap().success());
    let (status, errors) = server.ended();
    (status.signal(), program::without_times_of_entries(&errors))
}

/// Routes that fail in each way, once with `observed.logged` around them and once without.
const ONCE: &str = r#"import std/net/http (Refusal, Request, Response, Route)
import std/net/http/observed
import std/net/tcp
import std/observe/log

fn failing(request: Request) -> Response does Fail[Refusal], Fail[String] {
  match request.param("how")? {
    "fails" => Fail.raise("the disk is full")
    "panics" => panic("the list is empty")
    "refuses" => Fail.raise(http.refusal(502, "try again").with_cause("the bank is away"))
    _ => http.text("fine")
  }
}

fn main() {
  with log.to_standard_error(style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  http.serve(address, http.routed([
    Route.get("/alone/:how", failing),
    Route.get("/logged/:how", fn(request) {
      with observed.logged(request)
      failing(request)?
    }),
  ]))?
}
"#;

// [PRG-174], [PRG-299], [PRG-100]
#[test]
fn one_failure_is_one_entry_with_and_without_a_log_of_requests() {
    let server = Server::start("web_log_once", ONCE);
    let mut client = Client::connect(server.address);
    for place in ["alone", "logged"] {
        for (how, status) in [
            ("fails", 500),
            ("panics", 500),
            ("refuses", 502),
            ("goes", 200),
        ] {
            assert_eq!(client.get(&format!("/{place}/{how}")).status, status);
        }
    }
    drop(client);
    let (_, errors) = asked_to_stop(server);
    let kept = |line: &&str| !line.contains("listens");
    let entries: Vec<&str> = errors.lines().filter(kept).collect();
    let wanted = [
        (
            "ERROR request failed",
            "/alone/fails",
            "\"the disk is full\"",
        ),
        (
            "ERROR request panicked",
            "/alone/panics",
            "\"the list is empty\"",
        ),
        (
            "ERROR request failed",
            "/alone/refuses",
            "\"the bank is away\"",
        ),
        ("ERROR request ", "/logged/fails", "\"the disk is full\""),
        ("ERROR request ", "/logged/panics", "\"the list is empty\""),
        ("ERROR request ", "/logged/refuses", "\"the bank is away\""),
        ("INFO request ", "/logged/goes", ""),
    ];
    assert_eq!(entries.len(), wanted.len(), "{errors}");
    for (entry, (start, path, failure)) in entries.iter().zip(wanted) {
        assert!(entry.starts_with(start), "{errors}");
        assert!(entry.contains(&format!(" path={path} ")), "{errors}");
        let said = format!(" failure={failure}");
        assert_eq!(entry.contains(&said), !failure.is_empty(), "{errors}");
        let calls = entry.contains(" calls=[\"src/main.ast:");
        assert_eq!(calls, path.ends_with("panics"), "{errors}");
        let number = entry.contains(" request_id=");
        assert_eq!(number, path.starts_with("/logged"), "{errors}");
    }
}

// [PRG-299], [PRG-05], [PRG-191]
#[test]
fn a_server_that_is_asked_to_stop_writes_its_last_entry() {
    let server = Server::start("web_log_last", ONCE);
    drop(Client::connect(server.address));
    let (signal, errors) = asked_to_stop(server);
    assert_eq!(signal, Some(15));
    let lines: Vec<&str> = errors
        .lines()
        .filter(|line| line.starts_with("INFO"))
        .collect();
    assert!(
        lines
            .first()
            .unwrap()
            .starts_with("INFO listens address=127.0.0.1:")
    );
    assert!(
        lines
            .last()
            .unwrap()
            .starts_with("INFO listens no more address=127.0.0.1:")
    );
}
