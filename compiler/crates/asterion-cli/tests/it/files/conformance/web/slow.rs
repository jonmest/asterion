//! Clients of a server that send slowly or stop in the middle (PRG-18, PRG-19): they hold up
//! nobody else, the same on both targets.

use std::io::Write;
use std::time::Duration;

use super::limits::{answer, ask, connect};
use super::serving::{TARGETS, serving};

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
