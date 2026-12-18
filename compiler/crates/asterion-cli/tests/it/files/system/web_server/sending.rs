//! The client sends the body of a request in parts: to a raw server of the test under Node, and
//! not at all where there is no Node, as in a browser.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;

use super::basics;
use crate::files::system::browser;
use crate::files::system::deadline::DEADLINE;

/// What the raw server received: the lines of the head, and the chunks of the body.
struct Received {
    head: Vec<String>,
    chunks: Vec<Vec<u8>>,
}

/// Reads the head of a request, in lower case.
fn read_head(reader: &mut BufReader<TcpStream>) -> Vec<String> {
    let mut head = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim_end().to_lowercase();
        if line.is_empty() {
            return head;
        }
        head.push(line);
    }
}

/// Reads a request whose body comes in chunks, makes the file `got-1` in `folder` when the first
/// chunk came, and answers with how much came.
fn receive(stream: TcpStream, folder: &Path) -> Received {
    stream.set_read_timeout(Some(DEADLINE)).unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    let head = read_head(&mut reader);
    let mut chunks = Vec::new();
    loop {
        let mut size = String::new();
        reader.read_line(&mut size).unwrap();
        let size = usize::from_str_radix(size.trim(), 16).unwrap();
        let mut chunk = vec![0; size];
        reader.read_exact(&mut chunk).unwrap();
        if size > 0 {
            chunks.push(chunk);
            fs::write(folder.join(format!("got-{}", chunks.len())), "").unwrap();
        }
        // The line end after a chunk can come only with the next one.
        let mut end = [0; 2];
        reader.read_exact(&mut end).unwrap();
        if size == 0 {
            break;
        }
    }
    let total: usize = chunks.iter().map(Vec::len).sum();
    let body = format!("received {total} bytes");
    let answer = format!(
        "HTTP/1.1 201 Created\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    writer.write_all(answer.as_bytes()).unwrap();
    Received { head, chunks }
}

/// The program that sends two parts, and the second only when the raw server has the first.
const SENDER: &str = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/files with Files
import std/http with Http, HttpError, HttpParts

fn main() -> Unit does Async, Console, Files, Http, HttpParts, Fail[HttpError] {
  let request = http.request(Post, "http://ADDRESS/upload").with_header("content-type", "text/plain")
  let response = http.send_stream(request, fn(out) {
    out.write_text("first part, ")
    let mut tries = 0
    while tries < 1500 && !(try Files.info("FOLDER/got-1")).is_ok() {
      Async.sleep(Duration.millis(10))
      tries = tries + 1
    }
    out.write_text("second part")
  })
  Console.print_line("${response.status} ${response.text()}")
}
"#;

// [PRG-19]
#[test]
fn the_client_sends_a_body_in_parts_while_it_writes_them() {
    const NAME: &str = "system_parts_sending";
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(NAME);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let source = SENDER
        .replace("ADDRESS", &address.to_string())
        .replace("FOLDER", folder.to_str().unwrap());
    let server = thread::spawn(move || receive(listener.accept().unwrap().0, &folder));
    let output = basics::run(NAME, &source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "201 received 23 bytes\n"
    );
    let received = server.join().unwrap();
    assert_eq!(received.head[0], "post /upload http/1.1");
    assert!(
        received
            .head
            .contains(&"transfer-encoding: chunked".to_owned())
    );
    assert!(
        received
            .head
            .contains(&"content-type: text/plain".to_owned())
    );
    // The first part came before the program wrote the second one.
    assert_eq!(received.chunks, [&b"first part, "[..], &b"second part"[..]]);
}

// [PRG-19]
#[test]
fn without_node_a_body_in_parts_is_not_allowed() {
    let source = r#"import std/console with Console
import std/http with Http, HttpError, HttpParts

fn main() -> Unit does Console, Http, HttpParts {
  let sent = try http.send_stream(http.request(Post, "https://example.test/upload"), fn(out) {
    out.write_text("never")
  })
  match sent {
    Ok(_) => Console.print_line("sent")
    Err(error) => Console.print_line(error.display())
  }
}
"#;
    let page = "globalThis.fetch = async () => { throw new Error('fetch was called'); };";
    let printed = browser::run_in_page("system_parts_browser", source, page, 1);
    assert_eq!(
        printed,
        "`https://example.test/upload` cannot be used here::"
    );
}
