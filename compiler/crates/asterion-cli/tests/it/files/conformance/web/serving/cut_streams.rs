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

/// Reads the values, as a page does as well.
const CALLER: &str = r#"import std/encoding (Codec)
import std/async (Async)
import std/net/http (Http)
import std/net/remote (Api, CallProblem, Feed)

type Change = { title: String } deriving (Eq, Debug, Codec)

effect Notes {
  fn changes() -> Feed[Change] does Fail[CallProblem]
}

let api: Api = remote.api("/api/notes", version: "1")

fn at[T, E](address: String, body: fn() -> T does (Notes, E)) -> T does Http, E {
  let service = remote.service(api, address)
  handle body() { Notes.changes() => resume(service.call("changes").send_feed()) }
}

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
    with at(base)
    for change in Notes.changes()?.values()? { print_line("  ${change.title}") }
  }
  print_line("  ${ended.err().map(fn(problem) kind(problem, base.split("/").take(3).join("/"))).unwrap_or("the end")}")
}

fn main() {
  for way in ["cut", "half", "whole"] {
    let base = "http://ADDRESS/${way}"
    print_line(way)
    read(base)
  }
}
"#;

// [PRG-24]
#[test]
fn who_reads_a_stream_that_breaks_gets_what_came_and_then_the_reason() {
    let printed = same::same_client("native_cut_streams", SERVICE, CALLER);
    let broken = "\n  tea\n  Unreachable /WAY/api/notes/changes true\n";
    let ended = "\n  tea\n  the end\n";
    let broken = |way: &str| format!("{way}{}", broken.replace("WAY", way));
    assert_eq!(
        printed,
        format!("{}{}whole{ended}", broken("cut"), broken("half"))
    );
}
