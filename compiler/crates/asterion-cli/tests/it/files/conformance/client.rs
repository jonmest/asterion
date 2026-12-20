//! The client on the native target against servers of the same program: answers that point
//! elsewhere are followed as `fetch` of Node follows them, and connections are kept between
//! requests, also when the server closes them. Both targets print the same.

use super::same;

/// A server that answers whole requests with the address of the client, so that the client sees
/// whether it used the same connection. It closes the connection after `/close`, without saying so
/// in the answer.
const RAW: &str = r#"
fn raw(connection: Connection) -> Unit does Net, Async {
  defer Net.close(connection)
  let _ = try answer_all(connection)
}

fn answer_all(connection: local Connection) -> Unit does Net, Fail[NetError] {
  while let Some(line) = net.read_line(connection) {
    let mut header = net.read_line(connection)
    while header.is_some() && header != Some("") {
      header = net.read_line(connection)
    }
    let peer = connection.peer()
    net.write_text(connection, "HTTP/1.1 200 OK\r\ncontent-length: ${peer.to_bytes().len()}\r\n\r\n${peer}")
    if line.starts_with("GET /close") {
      return
    }
  }
}
"#;

/// A web server whose paths `/r301` to `/r308` answer with that status and the `location` of
/// their query, and whose other paths say what the request was.
const ROUTE: &str = r#"
fn moved(status: u16, request: local Request) -> Response {
  let answer = http.response(status, "moved")
  match http.query(request, "to") {
    Some(to) => answer.with_header("location", to)
    None => answer
  }
}

fn route(request: Request) -> Response {
  let path = http.path(request)
  if path.ends_with("/r300") { return moved(300, request) }
  if path.ends_with("/r301") { return moved(301, request) }
  if path.ends_with("/r302") { return moved(302, request) }
  if path.ends_with("/r303") { return moved(303, request) }
  if path.ends_with("/r304") { return moved(304, request) }
  if path.ends_with("/r307") { return moved(307, request) }
  if path.ends_with("/r308") { return moved(308, request) }
  if path == "/loop" { return http.response(302, "again").with_header("location", "/loop") }
  let shown = fn(name) http.header(request, name).unwrap_or("-")
  let query = http.query(request, "q").unwrap_or("-")
  let body = request.body.len()
  let host = shown("host").split(":").first().unwrap_or("-")
  http.response(200, "${request.method} ${path} q=${query} ${body} bytes, type ${shown("content-type")}, authorization ${shown("authorization")}, cookie ${shown("cookie")}, host ${host}")
}

fn kind(problem: HttpProblem) -> String {
  match problem {
    BadUrl => "BadUrl"
    Refused(_) => "Refused"
    NameNotFound(_) => "NameNotFound"
    TimedOut(_) => "TimedOut"
    Closed(_) => "Closed"
    NoAnswer(message) => if message.starts_with("no answer came (") { "NoAnswer" } else { message }
    NotText => "NotText"
    InUse => "InUse"
    NotAllowed => "NotAllowed"
  }
}

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${(try http.text(response)).unwrap_or("?")}"
    Err(error) => kind(error.problem)
  }
}

fn to(path: String, location: String) -> String {
  "${path}?${http.encode_query([("to", location)])}"
}

fn asked(method: Method, url: String) -> Request {
  http.request(method, url).with_text("hello").with_header("content-type", "text/plain")
    .with_header("authorization", "secret").with_header("cookie", "c=1")
}
"#;

/// The client: kept connections, then answers that point elsewhere.
const MAIN: &str = r#"
fn main() -> Unit does Http, HttpParts, HttpServer, Net, Async, Console, Fail[HttpError] {
  let ended = try async.scope(fn(scope) {
    let listener = (try Net.listen("127.0.0.1:0")).unwrap_or_else(fn(_) panic("no listener"))
    let raw_address = net.address(listener)
    Net.stop(listener)
    async.start(scope, fn() { let _ = try net.serve(raw_address, raw) })
    let server = HttpServer.listen("127.0.0.1:0")
    let address = http.address(server)
    HttpServer.stop(server)
    async.start(scope, fn() http.serve(address, route))
    let raw_base = "http://${raw_address}"
    while (try http.get("${raw_base}/ready")).is_err() || (try http.get("http://${address}/ready")).is_err() {
      Async.sleep(Duration.millis(10))
    }
    let again = [0, 1, 2].map(fn(_) (try http.get("${raw_base}/keep")).map(fn(r) http.text(r)))
    print_line("kept: ${again[0] == again[1] || again[1] == again[2] || again[0] == again[2]}")
    let closed = [0, 1, 2].map(fn(_) shown(try http.get("${raw_base}/close")).starts_with("200"))
    print_line("closed by the server: ${closed.debug()}")
    let base = "http://${address}"
    for status in ["301", "302", "303", "307", "308"] {
      for method in [Method.Post, Method.Put] {
        print_line("${status} ${method}: ${shown(try http.send(asked(method, to("${base}/r${status}", "/end"))))}")
      }
    }
    let other = "http://localhost:${address.split(":").last().unwrap_or("")}/end"
    print_line("other origin: ${shown(try http.send(asked(Get, to("${base}/r302", other))))}")
    print_line("relative: ${shown(try http.get(to("${base}/a/b/r302", "../c?q=1")))}")
    print_line("no location: ${shown(try http.get("${base}/r302"))}")
    print_line("300: ${shown(try http.get(to("${base}/r300", "/end")))}")
    print_line("304: ${shown(try http.get(to("${base}/r304", "/end")))}")
    print_line("loop: ${shown(try http.get("${base}/loop"))}")
    print_line("ftp: ${shown(try http.get(to("${base}/r302", "ftp://example.com/")))}")
    let parts = fn(status) shown(try http.send_stream(http.request(Post, to("${base}/r${status}", "/end")), fn(out) {
      http.write_text(out, "abc")
    }))
    print_line("in parts, 307: ${parts("307")}")
    print_line("in parts, 303: ${parts("303")}")
    Fail.raise(HttpError { url: "the end", problem: BadUrl })
  })
  print_line(ended.map_err(fn(error) error.url).debug())
}
"#;

// [PRG-16], [PRG-19]
#[test]
fn the_client_on_native_keeps_connections_and_follows_answers_as_fetch_does() {
    let imports = "import std/async with Async\n\
                   import std/clock with Duration\n\
                   import std/http with HttpError, Http, HttpParts, HttpProblem, HttpServer, \
                   Method, Request, Response\n\
                   import std/net with Connection, Net, NetError\n";
    let source = format!("{imports}{RAW}{ROUTE}{MAIN}");
    let printed = same::same_on_both("native_client", &source);
    let end = |method: &str, bytes: u8, kind: &str| {
        format!(
            "{method} /end q=- {bytes} bytes, type {kind}, authorization secret, cookie c=1, host"
        )
    };
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.first(), Some(&"kept: true"), "{printed}");
    assert_eq!(
        lines.get(1),
        Some(&"closed by the server: [true, true, true]"),
        "{printed}"
    );
    let expected = [
        format!("301 POST: 200 {}", end("GET", 0, "-")),
        format!("301 PUT: 200 {}", end("PUT", 5, "text/plain")),
        format!("302 POST: 200 {}", end("GET", 0, "-")),
        format!("302 PUT: 200 {}", end("PUT", 5, "text/plain")),
        format!("303 POST: 200 {}", end("GET", 0, "-")),
        format!("303 PUT: 200 {}", end("GET", 0, "-")),
        format!("307 POST: 200 {}", end("POST", 5, "text/plain")),
        format!("307 PUT: 200 {}", end("PUT", 5, "text/plain")),
        format!("308 POST: 200 {}", end("POST", 5, "text/plain")),
        format!("308 PUT: 200 {}", end("PUT", 5, "text/plain")),
    ];
    for (line, expected) in lines.iter().skip(2).zip(&expected) {
        assert!(line.starts_with(expected.as_str()), "{line}\n{expected}");
    }
    let rest: Vec<&str> = lines.iter().skip(12).copied().collect();
    assert_eq!(
        rest.iter()
            .map(|line| line.split(" bytes").next().unwrap_or(line))
            .collect::<Vec<_>>(),
        [
            "other origin: 200 GET /end q=- 0",
            "relative: 200 GET /a/c q=1 0",
            "no location: 302 moved",
            "300: 300 moved",
            "304: 304 ",
            "loop: NoAnswer",
            "ftp: NoAnswer",
            "in parts, 307: NoAnswer",
            "in parts, 303: 200 GET /end q=- 0",
            "Err(\"the end\")",
        ],
        "{printed}"
    );
    assert!(
        rest.first()
            .is_some_and(|line| line.contains("authorization -, cookie -, host localhost")),
        "{printed}"
    );
}
