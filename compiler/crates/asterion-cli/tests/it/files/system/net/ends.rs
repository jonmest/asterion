//! Connections at their ends: a program without a file left, a task that stops waiting, and the good-bye of TLS.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::files::conformance::tls::{Servers, certificates};
use crate::files::folder;

/// Builds a program, and gives its executable.
fn built(name: &str, source: &str) -> PathBuf {
    let place = folder::empty(name);
    fs::write(place.join("src/main.ast"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "."])
        .current_dir(&place)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    place.join("dist/main")
}

/// What a server answers to one line, or nothing within a second.
fn asked(address: &str) -> Option<String> {
    let mut stream = TcpStream::connect(address).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    stream.write_all(b"hello\n").ok()?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).ok()?;
    Some(line)
}

// [PRG-182]
#[test]
fn a_server_goes_on_after_the_program_had_no_file_left() {
    let program = built(
        "net_no_file_left",
        r#"import std/net/tcp
import std/observe/log

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  tcp.serve(address, fn(connection) {
    while let Some(line) = connection.read_line()? { connection.write_text("${line}\n")? }
  })?
}
"#,
    );
    let mut running = Command::new("sh")
        .args(["-c", "ulimit -n 40; exec \"$0\""])
        .arg(program)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut address = String::new();
    BufReader::new(running.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    let address = address.trim();
    while asked(address).is_none() {
        thread::sleep(Duration::from_millis(20));
    }
    // The system takes them for the program, which cannot have all of them.
    let many: Vec<_> = (0..60).map(|_| TcpStream::connect(address)).collect();
    thread::sleep(Duration::from_millis(300));
    assert_eq!(running.try_wait().unwrap(), None);
    drop(many);
    let answers: Vec<_> = (0..20).filter_map(|_| asked(address)).take(1).collect();
    running.kill().unwrap();
    assert_eq!(answers, ["hello\n"]);
    let mut said = String::new();
    let mut errors = running.stderr.take().unwrap();
    errors.read_to_string(&mut said).unwrap();
    running.wait().unwrap();
    let full = "the system gives the program no more connections, and others wait";
    assert_eq!(said.matches(full).count(), 1, "{said}");
}

// [PRG-17]
#[test]
fn a_limit_of_time_around_reading_loses_nothing() {
    let program = built(
        "net_limits_of_time",
        r#"import std/async (Async)
import std/net/tcp (Connection)
import std/observe/log
import std/time (duration)

/// Whether `numbers` lines come whole and in order to a task that stops waiting all the time.
fn main() {
  with log.to_standard_error(least: Warning)
  let numbers: usize = 400
  let server = fn(connection: Connection) {
    for number in 0..numbers {
      let text = "number ${number}\r\n"
      for part in [text.take(3), text.skip(3).take(number % 7), text.skip(3 + number % 7)] {
        connection.write_text(part)?
        if number % 5 == 0 { Async.sleep(duration"1ms") }
      }
    }
  }

  with address = tcp.served(server)?
  with connection = tcp.connect(address)?
  let mut lines: Array[String] = []
  let mut stopped = 0
  while lines.len() < numbers {
    match async.timeout(duration"1ms", fn() connection.read_line()?)? {
      Some(line) => lines = lines.push(line.unwrap_or("the end"))
      None => stopped += 1
    }
  }
  print_line("${lines == (0..numbers).map(fn(number) "number ${number}").to_array()} ${stopped > 10}")
}
"#,
    );
    let output = Command::new(program).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "true true\n");
}

// [PRG-62]
#[test]
fn a_limit_of_time_around_an_event_loses_nothing_of_it() {
    let program = built(
        "net_limits_around_events",
        r#"import std/async (Async)
import std/net/http (Client, HttpServer, Route)
import std/net/http/events
import std/observe/log
import std/time (duration)

fn main() {
  with log.to_standard_error(least: Warning)
  let route = Route.get(
    "/",
    fn(_) http.stream_answer("text/event-stream", fn(out) {
      for part in ["event: ti", "ck\r", "\nid: 7\ndata: o", "ne\nda", "ta: two\n\ndata: ", "three\n", "\n"] {
        out.write_text(part)
        Async.sleep(duration"60ms")
      }
    }),
  )

  with address = http.served(fn() HttpServer.serve("127.0.0.1:0", [route])?)?
  let news = events.listen(Client.new(address), "/")
  let mut stopped = 0
  while true {
    match async.timeout(duration"20ms", fn() news.next()?)? {
      Some(Some({ name, id, data, .. })) => print_line("${name.debug()} ${id.debug()} ${data.debug()}")
      Some(None) => break
      None => stopped += 1
    }
  }
  print_line("${stopped > 5}")
}
"#,
    );
    let output = Command::new(program).output().unwrap();
    let expected = "Some(\"tick\") Some(\"7\") \"one\\ntwo\"\nNone None \"three\"\ntrue\n";
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
}

/// Reads lines from a connection and from a file, each under a limit of time that is over again and again.
const IN_A_READ: &str = r#"import std/async (Async)
import std/net/tcp (Connection, Tcp, TcpError)
import std/observe/log (Log)
import std/system/env (Env)
import std/system/files (FileError, Files)
import std/time (duration)

let numbers: usize = 3000

fn line_of(number: usize) -> String { "number ${number}" }

fn from_a_connection() -> Unit does Tcp, Async, Console, Log, Fail[TcpError] {
  let server = fn(connection: Connection) {
    for number in 0..numbers {
      let text = "${line_of(number)}\n"
      for part in [text.take(3), text.skip(3).take(number % 7), text.skip(3 + number % 7)] {
        connection.write_text(part)?
        if number % 5 == 0 { Async.sleep(duration"20us") }
      }
    }
  }

  with address = tcp.served(server)?
  with connection = tcp.connect(address)?
  let mut lines: Array[String] = []
  while true {
    match async.timeout(duration"30us", fn() connection.read_line()?)? {
      Some(Some(line)) => lines = lines.push(line)
      Some(None) => break
      None => ()
    }
  }
  print_line("${lines == (0..numbers).map(line_of).to_array()}")
}

fn from_a_file(path: String) -> Unit does Files, Async, Console, Fail[FileError] {
  let file = files.open(path, Read)?
  let mut bytes: Array[u8] = []
  while true {
    match async.timeout(duration"20us", fn() file.read(100)?)? {
      Some([]) => break
      Some(part) => bytes = bytes.concat(part)
      None => ()
    }
  }
  print_line("${bytes == files.read_bytes(path)?}")
}

fn main() {
  with log.to_standard_error(least: Warning)
  from_a_connection()?
  from_a_file(Env.arguments()[0])?
}
"#;

// The time is often up while a thread of the runtime reads at this moment: what it takes then comes only once.
// [EFF-36]
#[test]
fn a_limit_that_is_over_in_the_middle_of_a_read_loses_nothing() {
    let program = built("net_limits_in_a_read", IN_A_READ);
    let path = program.with_extension("txt");
    let lines: Vec<String> = (0..20_000).map(|number| format!("{number}\n")).collect();
    fs::write(&path, lines.concat()).unwrap();
    let output = Command::new(program).arg(&path).output().unwrap();
    let failure = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "true\ntrue\n",
        "{failure}"
    );
}

// [EFF-46]
#[test]
fn a_limit_that_is_over_before_its_body_gives_what_the_body_took() {
    let program = built(
        "net_limit_and_channel",
        r#"import std/async (Async, Channel)
import std/time (Clock, duration)

/// Calculates for longer than the limit, in which nothing can stop it.
fn calculate() -> Unit does Clock {
  let start = Clock.elapsed()
  while Clock.elapsed() - start < duration"250ms" { () }
}

fn main() {
  let found = async.scope(fn(tasks) {
    let line: Channel[i32] = tasks.channel(10)
    for number in 0..5 { let _ = line.send_now(number) }
    // On a busy machine, the task can wait much longer than a millisecond for its turn.
    (0..5).map(fn(_) async.timeout(duration"200ms") {
      // The time begins to count where the task waits for the first time.
      Async.sleep(duration"1ms")
      let number = line.receive()
      calculate()
      number
    }).to_array()
  })
  print_line("${found == (0..5).map(fn(number) Some(Some(number))).to_array()}")
}
"#,
    );
    let output = Command::new(program).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "true\n");
}

/// A server of Node that says one line over TLS.
const ONE_LINE: &str = r#"
const fs = require("node:fs");
const path = require("node:path");
const read = (name) => fs.readFileSync(path.join(process.argv[1], name));
const options = { key: read("key.pem"), cert: read("localhost.pem") };
const server = require("node:tls").createServer(options, (socket) => {
  socket.on("error", () => {});
  socket.write("hello\n");
});
server.listen(0, "127.0.0.1", () => console.log(server.address().port));
"#;

/// The first five bytes of each part of TLS that one side sent: its kind, a version, and its length.
fn heads(sent: &[u8]) -> Vec<[u8; 5]> {
    let mut heads = Vec::new();
    let mut rest = sent;
    while let Some((head, after)) = rest.split_first_chunk::<5>() {
        heads.push(*head);
        let length = usize::from(u16::from_be_bytes([head[3], head[4]]));
        rest = after.get(length..).unwrap_or_default();
    }
    heads
}

// [PRG-17]
#[test]
fn a_connection_with_tls_that_is_closed_says_good_bye() {
    let servers = Servers::of(ONE_LINE);
    let between = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = between.local_addr().unwrap().port();
    let program = built(
        "net_good_bye",
        &r#"import std/net/tcp

fn main() {
  with connection = tcp.connect("localhost:PORT", tls: true)?
  print_line(connection.read_line()?.unwrap_or(""))
}
"#
        .replace("PORT", &port.to_string()),
    );
    let mut running = Command::new(program)
        .env("SSL_CERT_FILE", certificates().join("root.pem"))
        .stdout(Stdio::null())
        .spawn()
        .unwrap();

    let (mut client, _) = between.accept().unwrap();
    let mut server = TcpStream::connect(format!("127.0.0.1:{}", servers.ports[0])).unwrap();
    let (mut from_server, mut to_client) =
        (server.try_clone().unwrap(), client.try_clone().unwrap());
    let back = thread::spawn(move || io::copy(&mut from_server, &mut to_client));
    let mut sent = Vec::new();
    let mut some = [0; 4096];
    while let Ok(count @ 1..) = client.read(&mut some) {
        sent.extend_from_slice(&some[..count]);
        server.write_all(&some[..count]).unwrap();
    }
    drop(server.shutdown(Shutdown::Both));
    drop(back.join());
    assert!(running.wait().unwrap().success());
    // The program sent no text. The last part is an alert: two bytes, one for their kind, and sixteen that seal them.
    assert_eq!(heads(&sent).last(), Some(&[23, 3, 3, 0, 19]));
}
