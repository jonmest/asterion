//! Streams of `std/net/remote` over a real connection: a service sends values over time as the events
//! of one long response, and a caller reads them with the `fetch` of the platform, in parts.

use super::basics;

const PROGRAM: &str = r#"import std/encoding (Codec)
import std/async (Async, Publisher)
import std/net/http (Http, HttpStream, Request, Response, Route)
import std/net/remote (Api, CallProblem, Feed)
import std/observe/log
import std/time (Duration)

type Change = { title: String } deriving (Eq, Debug, Codec)

effect Notes {
  fn add(title: String) -> Unit does Fail[CallProblem]
  fn changes() -> Feed[Change] does Fail[CallProblem]
}

let api: Api = remote.api("/api/notes", version: "1")

fn at[T, E](address: String, body: fn() -> T does (Notes, E)) -> T does Http, E {
  let service = remote.service(api, address)
  handle body() {
    Notes.add(title) => resume(service.call("add").argument("title", title).send())
    Notes.changes() => resume(service.call("changes").send_feed())
  }
}

fn answer(request: Request) -> Response does Notes, Http, HttpStream, Async {
  with call = remote.answer(api, request)
  match call.operation() {
    "add" => call.reply(Notes.add(call.argument("title")?))
    "changes" => call.reply_feed(Notes.changes())
    _ => call.unknown()
  }
}

fn serving[T, E](news: Publisher[Change], body: fn() -> T does (Notes, E)) -> T does Async, E {
  handle body() {
    Notes.add(title) => resume(Ok(news.publish(Change { title })))
    Notes.changes() => resume(Ok(Feed.new(news.subscribe(8).stream())))
  }
}

/// Opens the stream, adds two notes, and reads their changes as they come.
fn read(address: String) -> Array[String] does Http, Async, Fail[CallProblem] {
  with at(address)
  let changes = Notes.changes()?
  Notes.add("tea")?
  Notes.add("cake")?
  let mut titles: Array[String] = []
  for change in changes.values()? {
    titles = titles.push(change.title)
    if titles.len() == 2 { break }
  }
  titles
}

/// Waits until the service has no subscriber, for at most ten seconds.
fn left(news: Publisher[Change]) -> usize does Async {
  let mut tries = 0
  while news.subscribers() > 0 && tries < 1000 {
    Async.sleep(Duration.millis(10))
    tries = tries + 1
  }
  news.subscribers()
}

fn main() {
  with log.to_standard_error(least: Warning)
  with scope = async.scope
  let news: Publisher[Change] = scope.publisher()
  with url = http.served(fn() {
    with serving(news)
    http.serve("127.0.0.1:0", [Route.all(answer)])?
  })?
  print_line(read(url).debug())
  print_line("subscribers left: ${left(news)}")
}
"#;

// [PRG-24], [PRG-19]
#[test]
fn a_caller_reads_the_values_of_a_stream_as_they_come_and_leaves_when_it_closes() {
    let output = basics::run("system_remote_streams", PROGRAM);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout, "Ok([\"tea\", \"cake\"])\nsubscribers left: 0\n");
}
