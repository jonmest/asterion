//! What the client of `std/net/http` does with a body that is packed.

use std::process::Command;

use crate::files::folder;

/// A server whose answers are packed, and two requests, of which the second wants them as they are.
const AS_IT_CAME: &str = r#"import std/encoding/compress
import std/net/http with Header, Http, HttpServer, Request, Response, Route

fn main() {
  let small = compress.pack(Gzip, "tea".to_bytes())
  let packed = fn(_) {
    let headers = [Header { name: "content-encoding", value: "gzip" }]
    Response { status: 200, headers, body: small, url: "", cause: None }
  }
  with url = http.served(fn() HttpServer.serve("127.0.0.1:0", [Route.get("/", packed)])?)?
  let request = Request.new(Get, url)
  print_line(Http.send(request)?.read_text()?)
  let plain = Http.send(request.with_header("Accept-Encoding", "identity"))?
  print_line("${plain.body == small} ${plain.header("content-encoding").debug()}")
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
