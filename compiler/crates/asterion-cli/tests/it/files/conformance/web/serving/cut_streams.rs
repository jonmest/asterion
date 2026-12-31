//! Calls of `std/net/remote` that give values over time, of both targets, to a service whose connection
//! breaks. The service is a native program that writes what a service would, and closes the connection.

use crate::files::conformance::same;

/// A service that sends events, and closes the connection after the first one, in the middle of the
/// second one, or after the end of the answer.
const SERVICE: &str = r#"import std/async
import std/net/tcp (Connection, Tcp, TcpError)

fn chunk(connection: Connection, text: String) -> Unit does Tcp, Fail[TcpError] {
  connection.write_text("${text.byte_len().to_base(16)}\r\n${text}\r\n")?
}

fn answer(connection: Connection) -> Unit does Tcp, Fail[TcpError] {
  let line = connection.read_line()?.unwrap_or("")
  while let Some(header) = connection.read_line()? {
    if header.is_empty() { break }
  }

  if line.starts_with("GET ") {
    return connection.write_text("HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok")?
  }

  // It says that it closes after a whole answer, or the client could begin its next request on the connection.
  let close = if line.contains("/whole/") { "connection: close\r\n" } else { "" }
  connection.write_text("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n${close}transfer-encoding: chunked\r\n\r\n")?
  chunk(connection, ": a comment\n\ndata: {\"title\":\"tea\"}\n\n")?

  if line.contains("/half/") { chunk(connection, "data: {\"title\":\"ca")? }
  if line.contains("/whole/") { connection.write_text("0\r\n\r\n")? }
}
"#;

/// Reads the values as a caller and as a page do.
const CALLER: &str = r#"import std/encoding (Codec)
import std/async (Async)
import std/net/http (Http)
import std/net/remote (Api, CallProblem, Feed)
import std/net/remote/calling

type Change = { title: String } deriving (Eq, Debug, Codec)

effect Notes {
  fn changes() -> Feed[Change]
} deriving (Remote)

fn api() -> Api { Api { path: "/api/notes", version: "1" } }

fn kind(problem: CallProblem, base: String) -> String {
  match problem {
    Unreachable { address, reason, .. } => {
      "Unreachable ${address.replace(base, "")} ${reason.starts_with("the connection was lost: ")}"
    }
    Unreadable(reason) => "Unreadable ${reason}"
    other => other.debug()
  }
}

/// The titles that came, one after the other, and how it ended.
fn read(base: String) -> Unit does Http, Async, Console {
  let ended: Result[Unit, CallProblem] = attempt {
    Notes.at(base) {
      for change in Notes.changes().values()? { print_line("  ${change.title}") }
    }?
  }
  print_line("  ${ended.err().map(fn(problem) kind(problem, base.split("/").take(3).join("/"))).unwrap_or("the end")}")
}

/// What a page hears that keeps its requests as values.
fn listened(base: String) -> Unit does Http, Console {
  let request = calling.request(api(), base, NotesCall.Changes)
  calling.follow(request, fn(event) match event {
    Answered(answer) => print_line("  open ${answer.status}")
    Data(text) => print_line("  ${text}")
    End => print_line("  the end")
    Broken(error) => print_line("  broken ${error.problem.debug().starts_with("ConnectionLost(")}")
    Garbled(reason) => print_line("  garbled ${reason}")
  })
}

fn main() {
  for way in ["cut", "half", "whole"] {
    let base = "http://ADDRESS/${way}"
    print_line(way)
    read(base)
    listened(base)
  }
}
"#;

// [PRG-24]
#[test]
fn who_reads_a_stream_that_breaks_gets_what_came_and_then_the_reason() {
    let printed = same::same_client("native_cut_streams", SERVICE, CALLER);
    let broken = "\n  tea\n  Unreachable /WAY/api/notes/changes true\n  open 200\n  \
                  {\"title\":\"tea\"}\n  broken true\n";
    let ended = "\n  tea\n  the end\n  open 200\n  {\"title\":\"tea\"}\n  the end\n";
    let broken = |way: &str| format!("{way}{}", broken.replace("WAY", way));
    assert_eq!(
        printed,
        format!("{}{}whole{ended}", broken("cut"), broken("half"))
    );
}
