//! What the client of `std/http` does with a body that is packed.

use std::process::Command;

use crate::files::folder;

/// A server whose answers are packed, and two requests, of which the second wants them as they are.
const AS_IT_CAME: &str = r#"import std/core/console
import std/async with Async
import std/compress
import std/http with Header, Http, HttpError, HttpServer, Response

fn main() -> Unit does Http, HttpServer, Async, Console, Fail[HttpError] {
  let server = HttpServer.listen("127.0.0.1:0")?
  defer HttpServer.stop(server)
  let small = compress.pack(Gzip, "tea".to_bytes())
  with scope = async.scope
  async.start(scope, fn() {
    for _ in 0..2 {
      let headers = [Header { name: "content-encoding", value: "gzip" }]
      HttpServer.answer(HttpServer.next(server)?, Response { status: 200, headers, body: small })?
    }
  })
  let request = http.request(Get, "http://${http.address(server)}/")
  console.print_line(http.send(request)?.text()?)
  let plain = http.send(request.with_header("Accept-Encoding", "identity"))?
  console.print_line("${plain.body == small} ${plain.header("content-encoding").debug()}")
}
"#;

// [PRG-16]
#[test]
fn a_request_for_no_encoding_gets_the_bytes_as_they_are_kept() {
    let folder = folder::empty("http_as_it_came");
    folder::write(&folder.join("src/main.ast"), AS_IT_CAME);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let problem = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{problem}");
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "tea\ntrue Some(\"gzip\")\n");
}
