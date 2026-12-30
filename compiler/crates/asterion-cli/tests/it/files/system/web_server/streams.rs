//! Streams of `std/net/remote` over a real connection: a service sends values over time as the events
//! of one long response, and a caller reads them with the `fetch` of the platform, in parts.

use super::basics;

const PROGRAM: &str = r#"import std/async (Async, Publisher)
import std/observe/log
import std/time (Duration)
import std/net/http (Http, HttpServer, HttpStream, Request, Response, Route)
import std/net/remote (Api, CallProblem, Feed)
import std/net/remote/calling

type Change = { title: String } deriving (Eq, Debug, Codec)

effect Notes {
  fn add(title: String) -> Unit
  fn changes() -> Feed[Change]
} deriving (Remote)

fn api() -> Api { Api { path: "/api/notes", version: "1" } }

fn serving[T, E](news: Publisher[Change], body: fn() -> T does (Notes, E)) -> T does Async, E {
  handle body() {
    Notes.add(title) => resume(news.publish(Change { title }))
    Notes.changes() => resume(Feed.new(news.subscribe(8).stream()))
  }
}

fn answer(news: Publisher[Change], request: Request) -> Response does Http, HttpStream, Async {
  let serve = fn(call) serving(news) { Notes.serve(call) }
  match calling.answer_in_parts(api(), request, serve) {
    Some(response) => response
    None => http.text("not found", status: 404)
  }
}

/// Opens the stream, adds two notes, and reads their changes as they come.
fn read(address: String) -> Array[String] does Http, Async, Fail[CallProblem] {
  Notes.through(fn(call) calling.send(api(), address, call)?) {
    let changes = Notes.changes()
    Notes.add("tea")
    Notes.add("cake")
    let mut titles: Array[String] = []
    for change in changes.values()? {
      titles = titles.push(change.title)
      if titles.len() == 2 { break }
    }
    titles
  }?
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
  let routes = [Route.all(fn(request) answer(news, request))]
  with url = http.served(fn() HttpServer.serve("127.0.0.1:0", routes)?)?
  Console.print_line(read(url).debug())
  Console.print_line("subscribers left: ${left(news)}")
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
