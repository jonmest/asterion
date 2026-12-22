//! Encoded bodies of answers (PRG-16) that a server of Node sends in odd ways: the client of each
//! target reads the same.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};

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
const CLIENT: &str = r#"import std/http with Http, HttpError

fn shown(path: String) -> String does Http {
  match try http.get("http://127.0.0.1:PORT${path}") {
    Ok(response) => "read ${(try http.text(response)).unwrap_or("?")}"
    Err(error) => match error.problem {
      NoAnswer(_) => "NoAnswer"
      problem => problem.debug()
    }
  }
}

fn main() -> Unit does Http, Console {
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
        "/six: NoAnswer\n/empty: read \n"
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
         /junk: NoAnswer\n\
         /frames: read hello world\n\
         /no-frame: NoAnswer\n\
         /deflate: read hello \n\
         /br: read hello \n\
         /endless: read hello \n"
    );
}
