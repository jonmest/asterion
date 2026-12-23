//! Files, connections, streams, and requests that a program forgets to close: on the native target
//! each is closed when the last reference to it goes (PRG-13, PRG-16 to PRG-19), so a program that
//! may have few files open goes on.

use std::process::Command;

use crate::files::conformance::same;

/// Forgets more files, connections, and streams than the program may have open, some of them after
/// closing them. The server sees that a forgotten connection ended.
const FORGETS: &str = r#"import std/async with Async
import std/clock with Duration
import std/system/files with File, FileError, Files
import std/http with Http, HttpError, HttpServer
import std/net with Net, NetError

fn forgotten_files() -> usize does Files, Fail[FileError] {
  Files.write_text("a.txt", "one\ntwo\n")?
  let mut read: usize = 0
  for turn in 0..200 {
    let file = files.open("a.txt", Read)?
    if file.read_line(file)? == Some("one") { read = read + 1 }
    if turn % 2 == 0 { file.close(file) }
  }
  read
}

fn kept_file() -> File does Files, Fail[FileError] { files.open("a.txt", Read)? }

fn say_hello(address: String) -> Unit does Net, Fail[NetError] {
  net.write_text(Net.connect(address)?, "hello")?
}

fn forgotten_connections() -> usize does Net, Fail[NetError] {
  let listener = Net.listen("127.0.0.1:0")?
  let mut ended: usize = 0
  for _ in 0..200 {
    say_hello(net.address(listener))?
    let other = Net.accept(listener)?
    let mut part = Net.read(other, 100)?
    while part.len() > 0 { part = Net.read(other, 100)? }
    ended = ended + 1
  }
  ended
}

fn forgotten_listener() -> String does Net, Fail[NetError] {
  net.address(Net.listen("127.0.0.1:0")?)
}

/// Forgets each listener, whose address is free then.
fn forgotten_listeners() -> usize does Net, Fail[NetError] {
  let address = forgotten_listener()?
  let mut listened: usize = 0
  for _ in 0..100 {
    let listener = Net.listen(address)?
    if net.address(listener) == address { listened = listened + 1 }
  }
  listened
}

fn forgotten_streams() -> usize does Async, Http, HttpServer, Fail[HttpError] {
  let server = HttpServer.listen("127.0.0.1:0")?
  let url = "http://${http.address(server)}/"
  let text = "x".repeat(300000)
  let mut answered: usize = 0
  for _ in 0..200 {
    if forgotten_stream(server, url, text)? == 10 { answered = answered + 1 }
  }
  answered
}

fn forgotten_stream(
  server: http.Server,
  url: String,
  text: String,
) -> usize does Async, Http, HttpServer, Fail[HttpError] {
  async.scope(fn(scope) {
    let client = async.spawn(scope, fn() {
      let stream = Http.open(http.request(Get, url))?
      Http.read(stream, 10)?.len()
    })
    HttpServer.answer(HttpServer.next(server)?, http.response(200, text))?
    async.wait(client)
  })?
}

fn forgotten_asked(server: http.Server) -> String does HttpServer, Fail[HttpError] {
  http.request_of(HttpServer.next(server)?).url
}

/// A request that a server forgets gets no answer, and its client goes on.
fn forgotten_request() -> Bool does Async, Http, HttpServer, Fail[HttpError] {
  let server = HttpServer.listen("127.0.0.1:0")?
  let result = async.timeout(Duration.seconds(10), fn() {
    async.scope(fn(scope) {
      let client = async.spawn(scope, fn() http.get("http://${http.address(server)}/"))
      let url = forgotten_asked(server)?
      async.wait(client).is_err() && url == "/"
    })?
  })?
  result == Some(true)
}

fn main() -> Unit does Async, Console, Files, Http, HttpServer, Net, Fail[FileError], Fail[NetError], Fail[HttpError] {
  print_line("files ${forgotten_files()?}")
  let file = kept_file()?
  print_line("kept ${file.read_line(file)?.unwrap_or("?")}")
  print_line("connections ${forgotten_connections()?}")
  print_line("listeners ${forgotten_listeners()?}")
  print_line("streams ${forgotten_streams()?}")
  print_line("request ${forgotten_request()?}")
  file.close(file)
}
"#;

// [PRG-13], [PRG-16], [PRG-17], [PRG-18]
#[test]
fn what_a_program_forgets_is_closed_on_native() {
    let place = same::package("forgotten", FORGETS);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "native"])
        .arg(&place)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new("sh")
        .args(["-c", "ulimit -n 60 && exec ../dist/forgotten"])
        .current_dir(place.join("work"))
        .env("ASTERION_CHECK_OBJECTS", "2")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "files 200\nkept one\nconnections 200\nlisteners 100\nstreams 200\nrequest true\n",
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}
