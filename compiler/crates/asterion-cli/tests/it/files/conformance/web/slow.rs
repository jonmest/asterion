//! Clients of a server that send slowly or stop in the middle (PRG-18, PRG-19): they hold up
//! nobody else, the same on both targets.

use std::io::Write;
use std::time::Duration;

use super::limits::{answer, ask, connect};
use super::serving::{TARGETS, by_node, serving};

/// How long an answer may take that nothing holds up.
const SOON: Duration = Duration::from_secs(4);

/// A server that answers with the path of the request and its body.
const ECHO: &str = r#"import std/async with Async
import std/http with HttpError, HttpServer, HttpSetup, Request
import std/string

fn main() -> Unit does Async, Console, HttpServer, HttpSetup, Fail[HttpError] {
  let settings = { http.settings() with connections: 2 }
  let probe = HttpSetup.listen("127.0.0.1:0", settings)
  let address = http.address(probe)
  HttpServer.stop(probe)
  print_line(address)
  http.serve_with(address, settings, fn(request: Request) {
    http.response(200, "${string.from_bytes(request.body).unwrap_or("?")}${request.url}")
  })
}
"#;

// [PRG-18]
#[test]
fn a_body_that_comes_slowly_holds_up_no_other_request_on_both_targets() {
    for target in TARGETS {
        let server = serving("slow_body", target, ECHO);
        let mut slow = connect(&server.port);
        let head = b"POST /slow HTTP/1.1\r\nhost: a\r\ncontent-length: 5\r\n\r\nhe";
        slow.write_all(head).unwrap();
        let mut quick = connect(&server.port);
        for path in ["/first", "/second"] {
            ask(&mut quick, path);
            assert!(answer(&mut quick, path, SOON), "{target}");
        }
        slow.write_all(b"llo").unwrap();
        assert!(answer(&mut slow, "hello/slow", SOON), "{target}");
    }
}

/// Opens two connections that take both places of a server, then ten that wait and are reset, and
/// closes the two. Then says what two new connections get, which need both places.
const RESETS: &str = r#"
const net = require("node:net");
const port = Number(process.env.PORT);
const wait = (time) => new Promise((done) => setTimeout(done, time));
const connect = () =>
  new Promise((done) => {
    const socket = net.connect(port, "127.0.0.1", () => done(socket));
    socket.on("error", () => done(null));
  });
const patiently = async () => {
  for (let turn = 0; turn < 200; turn += 1) {
    const socket = await connect();
    if (socket !== null) return socket;
    await wait(20);
  }
};
const ask = (socket, path) =>
  new Promise((done) => {
    if (socket === null) return done("refused");
    let text = "";
    const ended = (what) => done(what);
    socket.on("data", (part) => {
      text += part;
      if (text.endsWith(path)) ended(path);
    });
    socket.on("close", () => ended("closed"));
    setTimeout(() => ended("nothing"), 3000);
    socket.write(`GET ${path} HTTP/1.1\r\nhost: a\r\n\r\n`);
  });
(async () => {
  const first = [await patiently(), await connect()];
  console.log(await ask(first[0], "/a"), await ask(first[1], "/b"));
  for (let turn = 0; turn < 10; turn += 1) {
    const socket = await connect();
    socket.write("GET /left HTTP/1.1\r\n");
    await wait(10);
    socket.resetAndDestroy();
  }
  await wait(100);
  for (const socket of first) socket.destroy();
  const last = [await connect(), await connect()];
  console.log(await ask(last[0], "/c"), await ask(last[1], "/d"));
  process.exit();
})();
"#;

// [PRG-18]
#[test]
fn a_connection_that_is_reset_while_it_waits_costs_no_place_on_both_targets() {
    for target in TARGETS {
        let server = serving("slow_resets", target, ECHO);
        let printed = by_node(RESETS, &server.port);
        assert_eq!(printed, "/a /b\n/c /d\n", "{target}");
        assert_eq!(server.problems(), "", "{target}");
    }
}
