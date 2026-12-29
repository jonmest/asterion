//! Encoded bodies of answers (PRG-16) that a server of Node sends in odd ways: the client of each
//! target reads the same. And an answer that comes before the server has the body of the request.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::thread;

use crate::files::conformance::same;

/// Answers each path of `answers` with its encodings and its parts, one after another, and prints
/// its port.
const SERVER: &str = r#"
const http = require("node:http");
const zlib = require("node:zlib");
const hello = Buffer.from("hello ");
const world = Buffer.from("world");
const gzip = zlib.gzipSync;
const junk = Buffer.from("junkjunk");
const answers = {
  "/six": ["gzip, gzip, gzip, gzip, gzip, gzip", [hello]],
  "/empty": ["gzip", []],
  "/members": ["gzip", [Buffer.concat([gzip(hello), gzip(world)])]],
  "/later": ["gzip", [gzip(hello), gzip(world), Buffer.alloc(20)]],
  "/junk": ["gzip", [gzip(hello), junk]],
  "/frames": ["zstd", [zlib.zstdCompressSync(hello), zlib.zstdCompressSync(world)]],
  "/no-frame": ["zstd", [zlib.zstdCompressSync(hello), junk]],
  "/deflate": ["deflate", [zlib.deflateSync(hello), junk]],
  "/br": ["br", [zlib.brotliCompressSync(hello), junk]],
};
const endless = async (response) => {
  response.writeHead(200, { "content-encoding": "br" });
  response.write(zlib.brotliCompressSync(hello));
  while (!response.destroyed) {
    response.write(Buffer.alloc(16384, 65));
    await wait(1);
  }
};
const wait = (time) => new Promise((done) => setTimeout(done, time));
const server = http.createServer(async (request, response) => {
  response.on("error", () => {});
  if (request.url === "/endless") return endless(response);
  const [encoding, parts] = answers[request.url];
  response.writeHead(200, { "content-encoding": encoding });
  for (const part of parts) {
    if (response.destroyed) return;
    response.write(part);
    await wait(50);
  }
  response.end();
});
server.listen(0, "127.0.0.1", () => console.log(server.address().port));
"#;

/// Asks for each path of `PATHS`, and prints what came.
const CLIENT: &str = r#"import std/net/http with Http

fn shown(path: String) -> String does Http {
  match Http.get("http://127.0.0.1:PORT${path}") {
    Ok(response) => "read ${response.read_text().unwrap_or("?")}"
    Err(error) => match error.problem {
      Other(_) => "Other"
      problem => problem.debug()
    }
  }
}

fn main() {
  for path in PATHS { print_line("${path}: ${shown(path)}") }
}
"#;

/// A server of Node that is killed when the test ends.
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// What the client prints on both targets for these paths.
fn read(name: &str, paths: &str) -> String {
    let started = Command::new("node")
        .args(["-e", SERVER])
        .stdout(Stdio::piped())
        .spawn();
    let mut server = Server(started.unwrap());
    let mut port = String::new();
    let mut output = BufReader::new(server.0.stdout.take().unwrap());
    output.read_line(&mut port).unwrap();
    let source = CLIENT.replace("PORT", port.trim_end());
    same::same_on_both(name, &source.replace("PATHS", paths))
}

// [PRG-16]
#[test]
fn an_answer_with_too_many_encodings_is_refused_and_an_empty_one_is_empty() {
    assert_eq!(
        read("bodies_encodings", r#"["/six", "/empty"]"#),
        "/six: Other\n/empty: read \n"
    );
}

// [PRG-16]
#[test]
fn what_comes_after_the_end_of_an_encoded_body_is_read_as_fetch_does() {
    let paths =
        r#"["/members", "/later", "/junk", "/frames", "/no-frame", "/deflate", "/br", "/endless"]"#;
    assert_eq!(
        read("bodies_after", paths),
        "/members: read hello world\n\
         /later: read hello world\n\
         /junk: Other\n\
         /frames: read hello world\n\
         /no-frame: Other\n\
         /deflate: read hello \n\
         /br: read hello \n\
         /endless: read hello \n"
    );
}

/// Sends a body of 20 MB ten times, and prints how each one ended.
const LARGE: &str = r#"import std/net/http with Http, Request

fn main() {
  let body = Array.repeat(65, 20000000)
  for _ in 0..10 {
    let request = Request.new(Post, "http://127.0.0.1:PORT/").with_body(body, "application/octet-stream")
    match Http.send(request) {
      Err({ problem: Status(answer), .. }) => print_line("${answer.status} ${answer.read_text().unwrap_or("?")}")
      Err(error) => print_line(error.problem.debug())
      Ok(answer) => print_line("${answer.status} ${answer.read_text().unwrap_or("?")}")
    }
  }
}
"#;

// [PRG-186]
#[test]
fn an_answer_that_comes_before_the_whole_body_is_read_though_the_server_closed() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    // This ends with the program of the tests. It reads only the beginning of each request.
    drop(thread::spawn(move || {
        for connection in listener.incoming() {
            let mut connection = connection.unwrap();
            let _ = connection.read(&mut [0; 1024]).unwrap();
            let answer = "HTTP/1.1 413 Too Large\r\ncontent-length: 9\r\n\r\ntoo large";
            connection.write_all(answer.as_bytes()).unwrap();
        }
    }));
    let source = LARGE.replace("PORT", &port.to_string());
    let printed = same::printed_natively("bodies_early", &source);
    assert_eq!(printed, "413 too large\n".repeat(10));
}
