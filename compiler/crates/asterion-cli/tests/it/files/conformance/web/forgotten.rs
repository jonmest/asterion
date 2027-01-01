//! Files, connections, and answers that a program forgets to close: on the native target
//! each is closed when the last reference to it goes (PRG-13, PRG-16 to PRG-19), so a program that
//! may have few files open goes on.

use std::process::Command;

use crate::files::conformance::same;

/// Forgets more files, connections, and streams than the program may have open, some of them after
/// closing them. The server sees that a forgotten connection ended.
const FORGETS: &str = r#"import std/async (Async, Channel)
import std/observe/log (Log)
import std/system/files (File, FileError, Files)
import std/net/http (Client, Http, HttpError, HttpServer, Request, Route)
import std/net/tcp (Tcp, TcpError)
import std/time (Duration)

fn forgotten_files() -> usize does Files, Fail[FileError] {
  files.write_text("a.txt", "one\ntwo\n")?
  let mut read: usize = 0
  for turn in 0..200 {
    let file = files.open("a.txt", Read)?
    if file.read_line()? == Some("one") { read = read + 1 }
    if turn % 2 == 0 { file.close() }
  }
  read
}

fn kept_file() -> File does Files, Fail[FileError] { files.open("a.txt", Read)? }

fn say_hello(address: String) -> Unit does Tcp, Fail[TcpError] {
  tcp.open(address)?.write_text("hello")?
}

fn forgotten_connections() -> usize does Tcp, Async, Log, Fail[TcpError] {
  with scope = async.scope
  let ended: Channel[usize] = scope.channel(300)
  with address = tcp.served(fn(connection) {
    let mut size: usize = 0
    let mut part = connection.read()?
    while part.len() > 0 {
      size += part.len()
      part = connection.read()?
    }
    let _ = ended.send_now(size)
  })?
  let mut count: usize = 0
  for _ in 0..200 {
    if say_hello(address).is_ok() && ended.receive() == Some(5) { count += 1 }
  }
  count
}

fn forgotten_listener() -> String does Tcp, Fail[TcpError] {
  Tcp.listen("127.0.0.1:0", None)?.address()
}

/// Forgets each listener, whose address is free then.
fn forgotten_listeners() -> usize does Tcp, Fail[TcpError] {
  let address = forgotten_listener()?
  let mut listened: usize = 0
  for _ in 0..100 {
    if Tcp.listen(address, None)?.address() == address { listened = listened + 1 }
  }
  listened
}

fn forgotten_answers() -> usize does Async, Http, HttpServer, Log, Fail[HttpError] {
  let text = "x".repeat(300000)
  with url = http.served(fn() http.serve("127.0.0.1:0", http.routed([Route.get("/", fn(_) http.text(text))]))?)?
  let mut answered: usize = 0
  for _ in 0..200 { if first_part(url).map(fn(size) size > 0) == Ok(true) { answered += 1 } }
  answered
}

fn first_part(url: String) -> usize does Http, Fail[HttpError] {
  Client.new(url).open(Request.new(Get, "/"))?.body.next()?.map(fn(found) found.0.len()).unwrap_or(0)
}

fn main() {
  with log.to_standard_error(least: Warning)
  print_line("files ${forgotten_files()?}")
  let file = kept_file()?
  print_line("kept ${file.read_line()?.unwrap_or("?")}")
  print_line("connections ${forgotten_connections()?}")
  print_line("listeners ${forgotten_listeners()?}")
  print_line("answers ${forgotten_answers()?}")
  file.close()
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
        "files 200\nkept one\nconnections 200\nlisteners 100\nanswers 200\n",
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}
