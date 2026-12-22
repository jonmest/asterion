//! Streams of `std/remote` over a real connection: a service sends values over time as the events
//! of one long response, and a caller reads them with the `fetch` of the platform, in parts.

use super::basics;

const PROGRAM: &str = r#"import std/async with Async, Publisher
import std/clock with Duration
import std/console with Console
import std/http with Http, HttpError, HttpParts, HttpServer, Request, Response
import std/http/route
import std/remote with Api, CallProblem, Stream

type Change = { title: String } deriving (Eq, Debug, Codec)

effect Notes {
  fn add(title: String) -> Unit
  fn changes() -> Stream[Change]
} deriving (Remote)

fn api() -> Api { Api { path: "/api/notes", version: "1" } }

fn serving[T, E](news: Publisher[Change], body: fn() -> T does (Notes, E)) -> T does Async, E {
  handle body() {
    Notes.add(title) => resume(news.publish(Change { title }))
    Notes.changes() => resume(remote.stream(news.subscribe(8)))
  }
}

fn answer(news: Publisher[Change], request: Request) -> Response does Http, HttpParts, Async {
  let serve = fn(call) serving(news) { Notes.serve(call) }
  match remote.answer_in_parts(api(), request, serve) {
    Some(response) => response
    None => http.response(404, "not found")
  }
}

/// Opens the stream, adds two notes, and reads their changes as they come.
fn read(address: String) -> Array[String] does Http, Async, Fail[CallProblem] {
  Notes.through(fn(call) remote.send(api(), address, call)) {
    let changes = Notes.changes()
    Notes.add("tea")
    Notes.add("cake")
    let mut titles: Array[String] = []
    for _ in 0..2 {
      match changes.next() {
        Some(change) => titles = titles.push(change.title)
        None => titles = titles.push("the end")
      }
    }
    changes.close()
    titles
  }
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

type Done = | Done

fn main() -> Unit does Async, Console, Http, HttpParts, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  let _ = try async.scope(fn(scope) {
    let news: Publisher[Change] = scope.publisher()
    scope.start { let _ = try http.serve(address, [route.all(fn(request) answer(news, request))]) }
    Async.sleep(Duration.millis(50))
    Console.print_line((try read("http://${address}")).debug())
    Console.print_line("subscribers left: ${left(news)}")
    Fail.raise(Done)
  })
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
