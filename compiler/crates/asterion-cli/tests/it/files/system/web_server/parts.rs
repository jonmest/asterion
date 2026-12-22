//! Bodies in parts on the real server of `node:http`: a large answer, a client that reads slowly
//! or goes away, an upload, a refused upload, and events over time.

use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::thread::{self, sleep};
use std::time::Duration as Time;

use super::basics::Server;
use crate::files::system::deadline::DEADLINE;

/// A server in parts whose routes the tests below use. It waits for files in `FOLDER`, which the
/// test makes.
const SERVER: &str = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/files with Files
import std/http with Header, Http, HttpError, HttpParts, HttpServer, Request, Response, Writer
import std/http/route

/// Waits until the file `name` is there, for at most 15 seconds.
fn wait_for_file(name: String) -> Unit does Async, Files {
  let mut tries = 0
  while tries < 1500 && !(try Files.info("FOLDER/${name}")).is_ok() {
    Async.sleep(Duration.millis(10))
    tries = tries + 1
  }
}

fn count(request: Request) -> Response does HttpParts, Fail[HttpError] {
  let mut total: usize = 0
  http.reading(request, fn(next) {
    let mut part = next()
    while !part.is_empty() {
      total = total + part.len()
      part = next()
    }
  })
  http.response(200, "${total} bytes")
}

fn megabytes(out: local Writer, count: i32, says: Bool) -> Unit does Console, HttpParts, Fail[HttpError] {
  let part = "x".repeat(65536).to_bytes()
  for megabyte in 0..count {
    for _ in 0..16 { out.write(part) }
    if says { Console.print_line("wrote ${megabyte + 1}") }
  }
}

fn answer(request: Request) -> Response does Async, Console, Files, HttpParts, Fail[HttpError] {
  let binary = [Header { name: "content-type", value: "application/octet-stream" }]
  match request.path() {
    "/big" => http.response_stream(200, binary, fn(out) megabytes(out, 200, false))
    "/slow" => http.response_stream(200, binary, fn(out) {
      megabytes(out, 64, true)
      Console.print_line("slow done")
    })
    "/forever" => http.response_stream(200, binary, fn(out) {
      defer Console.print_line("forever ended")
      Console.print_line("forever started")
      while true {
        megabytes(out, 1, false)
        Async.sleep(Duration.millis(5))
      }
    })
    "/upload" => count(request)
    "/limited" => {
      let size = match request.header("content-length") {
        Some(text) => (try usize.parse(text)).unwrap_or(0)
        None => 0
      }
      if size > 1000000 { http.response(413, "too large") } else { count(request) }
    }
    "/events" => {
      let events = [Header { name: "content-type", value: "text/event-stream" }]
      http.response_stream(200, events, fn(out) {
        for number in 1..4 {
          out.write_text("data: ${number}\n\n")
          wait_for_file("read-${number}")
        }
      })
    }
    _ => http.response(404, "not found")
  }
}

fn main() -> Unit does Async, Console, Files, Http, HttpParts, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(answer).in_parts()])
}
"#;

/// The folder of the test `name`, which `Server::start` makes.
fn folder_of(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// Starts the server for the test `name`.
fn start(name: &str) -> Server {
    let source = SERVER.replace("FOLDER", folder_of(name).to_str().unwrap());
    Server::start(name, &source)
}

/// A raw connection to `address`, which waits up to 15 seconds for the server to listen.
fn connect(address: SocketAddr) -> TcpStream {
    let mut tries = 0;
    let stream = loop {
        match TcpStream::connect(address) {
            Ok(stream) => break stream,
            Err(error) => {
                tries += 1;
                assert!(tries < 750, "could not connect: {error}");
                sleep(Time::from_millis(20));
            }
        }
    };
    stream.set_read_timeout(Some(DEADLINE)).unwrap();
    stream.set_write_timeout(Some(DEADLINE)).unwrap();
    stream
}

/// Sends the head of a request, with `length` as its `content-length` if there is one.
fn send_head(stream: &mut TcpStream, head: &str, length: Option<usize>) {
    let mut text = format!("{head} HTTP/1.1\r\nHost: test\r\n");
    if let Some(length) = length {
        write!(text, "Content-Length: {length}\r\n").unwrap();
    }
    text.push_str("\r\n");
    stream.write_all(text.as_bytes()).unwrap();
}

/// Reads the head of an answer, and gives its status line and its header lines.
fn read_head(reader: &mut BufReader<TcpStream>) -> Vec<String> {
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim_end().to_owned();
        if line.is_empty() {
            return lines;
        }
        lines.push(line);
    }
}

/// The value of the header `name` among the lines of a head, without regard to case.
fn header<'head>(head: &'head [String], name: &str) -> Option<&'head str> {
    head.iter().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// The next chunk of a body in chunks, or `None` at its end.
fn read_chunk(reader: &mut BufReader<TcpStream>) -> Option<Vec<u8>> {
    let mut size = String::new();
    reader.read_line(&mut size).unwrap();
    let size = usize::from_str_radix(size.trim(), 16).unwrap();
    let mut chunk = vec![0; size];
    reader.read_exact(&mut chunk).unwrap();
    let mut end = [0; 2];
    reader.read_exact(&mut end).unwrap();
    (size > 0).then_some(chunk)
}

/// The largest peak resident size of `process` and the processes it started, in kilobytes.
fn peak_kilobytes(process: u32) -> u64 {
    let status = fs::read_to_string(format!("/proc/{process}/status")).unwrap_or_default();
    let own = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|value| value.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap_or(0);
    let tasks = fs::read_dir(format!("/proc/{process}/task")).unwrap();
    let mut peak = own;
    for task in tasks {
        let children = fs::read_to_string(task.unwrap().path().join("children")).unwrap();
        for child in children.split_whitespace() {
            peak = peak.max(peak_kilobytes(child.parse().unwrap()));
        }
    }
    peak
}

/// Waits for `line` among the lines of the program, and gives the lines before it.
fn wait_for(lines: &Receiver<String>, line: &str) -> Vec<String> {
    let mut before = Vec::new();
    loop {
        let next = lines.recv_timeout(DEADLINE).unwrap();
        if next == line {
            return before;
        }
        before.push(next);
    }
}

// [PRG-19]
#[test]
fn an_answer_of_200_megabytes_in_parts_keeps_the_memory_small() {
    const SIZE: usize = 200 * 1024 * 1024;
    let server = start("system_parts_big");
    let mut stream = connect(server.address);
    send_head(&mut stream, "GET /big", None);
    let mut reader = BufReader::new(stream);
    let head = read_head(&mut reader);
    assert_eq!(head[0], "HTTP/1.1 200 OK");
    assert_eq!(header(&head, "transfer-encoding"), Some("chunked"));
    let mut total = 0;
    while let Some(chunk) = read_chunk(&mut reader) {
        assert!(chunk.iter().all(|byte| *byte == b'x'));
        total += chunk.len();
    }
    assert_eq!(total, SIZE);
    let peak = peak_kilobytes(server.id());
    // Node itself takes about 50 MB. The whole body would take more than 200 MB.
    assert!(peak < 180 * 1024, "the peak was {peak} kB");
    assert_eq!(server.stop(), "");
}

// [PRG-19]
#[test]
fn a_client_that_reads_slowly_makes_the_writer_wait() {
    let mut server = start("system_parts_slow");
    let lines = server.lines();
    let mut stream = connect(server.address);
    send_head(&mut stream, "GET /slow", None);
    let mut reader = BufReader::new(stream);
    assert_eq!(read_head(&mut reader)[0], "HTTP/1.1 200 OK");
    drop(read_chunk(&mut reader).unwrap());
    // Without waiting, the writer would write all 64 MB in much less than a second.
    sleep(Time::from_millis(1500));
    let written = lines.try_iter().count();
    assert!(
        written < 32,
        "{written} MB were written while the client did not read"
    );
    let mut total = 0;
    while let Some(chunk) = read_chunk(&mut reader) {
        total += chunk.len();
    }
    assert_eq!(total, 64 * 1024 * 1024 - 65536);
    let later = wait_for(&lines, "slow done");
    assert_eq!(written + later.len(), 64);
    assert_eq!(server.stop(), "");
}

// [PRG-19], [EFF-21]
#[test]
fn a_client_that_goes_away_cancels_the_task_and_its_defer_runs() {
    let mut server = start("system_parts_gone");
    let lines = server.lines();
    let mut stream = connect(server.address);
    send_head(&mut stream, "GET /forever", None);
    let mut reader = BufReader::new(stream);
    assert_eq!(read_head(&mut reader)[0], "HTTP/1.1 200 OK");
    assert_eq!(wait_for(&lines, "forever started"), Vec::<String>::new());
    for _ in 0..20 {
        drop(read_chunk(&mut reader).unwrap());
    }
    drop(reader);
    assert_eq!(wait_for(&lines, "forever ended"), Vec::<String>::new());
    let mut again = connect(server.address);
    send_head(&mut again, "GET /missing", None);
    let mut reader = BufReader::new(again);
    assert_eq!(read_head(&mut reader)[0], "HTTP/1.1 404 Not Found");
    assert_eq!(server.stop(), "");
}

/// Sends a body of `size` bytes in a thread of its own, and gives the answer's head and body.
fn upload(address: SocketAddr, target: &str, size: usize) -> (Vec<String>, String) {
    let mut stream = connect(address);
    send_head(&mut stream, &format!("POST {target}"), Some(size));
    let mut writing = stream.try_clone().unwrap();
    let sender = thread::spawn(move || {
        let part = vec![b'u'; 65536];
        let mut left = size;
        while left > 0 {
            let now = left.min(part.len());
            writing.write_all(&part[..now]).unwrap();
            left -= now;
        }
    });
    let mut reader = BufReader::new(stream);
    let head = read_head(&mut reader);
    let length: usize = header(&head, "content-length").unwrap().parse().unwrap();
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    sender.join().unwrap();
    (head, String::from_utf8(body).unwrap())
}

// [PRG-19]
#[test]
fn an_upload_of_50_megabytes_is_read_in_parts_and_counted() {
    let server = start("system_parts_upload");
    let (head, body) = upload(server.address, "/upload", 50 * 1024 * 1024);
    assert_eq!(head[0], "HTTP/1.1 200 OK");
    assert_eq!(body, "52428800 bytes");
    assert_eq!(server.stop(), "");
}

// [PRG-19]
#[test]
fn a_body_over_the_limit_of_the_program_gets_413_before_it_is_read() {
    let server = start("system_parts_limited");
    let mut stream = connect(server.address);
    // The head promises a gigabyte, of which only one part comes.
    send_head(&mut stream, "POST /limited", Some(1 << 30));
    stream.write_all(&vec![b'u'; 65536]).unwrap();
    let mut reader = BufReader::new(stream);
    let head = read_head(&mut reader);
    assert_eq!(head[0], "HTTP/1.1 413 Payload Too Large");
    assert_eq!(header(&head, "connection"), Some("close"));
    let mut body = vec![0; 9];
    reader.read_exact(&mut body).unwrap();
    assert_eq!(body, b"too large");
    let mut rest = Vec::new();
    reader.read_to_end(&mut rest).unwrap();
    assert!(rest.is_empty());
    let (_, small) = upload(server.address, "/limited", 1000);
    assert_eq!(small, "1000 bytes");
    assert_eq!(server.stop(), "");
}

// [PRG-19]
#[test]
fn events_arrive_one_by_one_while_the_answer_goes_on() {
    let server = start("system_parts_events");
    let mut stream = connect(server.address);
    send_head(&mut stream, "GET /events", None);
    let mut reader = BufReader::new(stream);
    let head = read_head(&mut reader);
    assert_eq!(header(&head, "content-type"), Some("text/event-stream"));
    let mut events = Vec::new();
    while let Some(chunk) = read_chunk(&mut reader) {
        events.push(String::from_utf8(chunk).unwrap());
        // The program sends the next event only when it sees that this one came.
        let read = folder_of("system_parts_events").join(format!("read-{}", events.len()));
        fs::write(read, "").unwrap();
    }
    assert_eq!(events, ["data: 1\n\n", "data: 2\n\n", "data: 3\n\n"]);
    assert_eq!(server.stop(), "");
}
