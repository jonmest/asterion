//! The client of both targets against servers that are native programs: answers that point
//! elsewhere are followed as `fetch` follows them, and connections are kept between requests, also
//! when the server closes them. Both targets print the same.

use std::collections::BTreeSet;

use super::same;

/// A server that answers whole requests with the address of the client, so that the client sees
/// whether it used the same connection. It closes the connection after `/close`, without saying so
/// in the answer.
const RAW: &str = r#"
fn raw(connection: Connection) -> Unit does Net, Async {
  defer Net.close(connection)
  let _ = answer_all(connection)
}

fn answer_all(connection: local Connection) -> Unit does Net, Fail[NetError] {
  while let Some(line) = net.read_line(connection)? {
    let mut header = net.read_line(connection)?
    while header.is_some() && header != Some("") {
      header = net.read_line(connection)?
    }
    let peer = connection.peer()
    net.write_text(connection, "HTTP/1.1 200 OK\r\ncontent-length: ${peer.to_bytes().len()}\r\n\r\n${peer}")?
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

fn answer(request: Request) -> Response {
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
"#;

/// What the client shows of an answer.
const SHOWN: &str = r#"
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
    Unexpected(_) => "Unexpected"
    Unreadable(_) => "Unreadable"
  }
}

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${http.text(response).unwrap_or("?")}"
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
fn main() -> Unit does Http, Console, Fail[HttpError] {
  let address = "ADDRESS"
  let raw_base = "http://RAW"
  let again = [0, 1, 2].map(fn(_) http.get("${raw_base}/keep").map(fn(r) http.text(r)))
  print_line("kept: ${again[0] == again[1] || again[1] == again[2] || again[0] == again[2]}")
  let closed = [0, 1, 2].map(fn(_) shown(http.get("${raw_base}/close")).starts_with("200"))
  print_line("closed by the server: ${closed.debug()}")
  let base = "http://${address}"
  for status in ["301", "302", "303", "307", "308"] {
    for method in [Method.Post, Method.Put] {
      print_line("${status} ${method}: ${shown(http.send(asked(method, to("${base}/r${status}", "/end"))))}")
    }
  }
  let other = "http://localhost:${address.split(":").last().unwrap_or("")}/end"
  print_line("other origin: ${shown(http.send(asked(Get, to("${base}/r302", other))))}")
  print_line("relative: ${shown(http.get(to("${base}/a/b/r302", "../c?q=1")))}")
  print_line("no location: ${shown(http.get("${base}/r302"))}")
  print_line("300: ${shown(http.get(to("${base}/r300", "/end")))}")
  print_line("304: ${shown(http.get(to("${base}/r304", "/end")))}")
  print_line("loop: ${shown(http.get("${base}/loop"))}")
  print_line("ftp: ${shown(http.get(to("${base}/r302", "ftp://example.com/")))}")
}
"#;

/// A body in parts cannot be sent again, which only the native target has.
const PARTS: &str = r#"
fn main() -> Unit does Http, HttpParts, Console {
  let base = "http://ADDRESS"
  let parts = fn(status) shown(http.send_stream(http.request(Post, to("${base}/r${status}", "/end")), fn(out) {
    http.write_text(out, "abc")?
  }))
  print_line("in parts, 307: ${parts("307")}")
  print_line("in parts, 303: ${parts("303")}")
}
"#;

/// The servers print where they listen, and then go on until the test ends.
const SERVE: &str = r#"
fn main() -> Unit does HttpServer, Net, Async, Console, Fail[HttpError], Fail[NetError] {
  let server = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(server)
  HttpServer.stop(server)
  let listener = Net.listen("127.0.0.1:0")?
  async.scope(fn(scope) {
    scope.spawn(fn() http.serve(address, [route.all(answer)])?)
    print_line(address)
    print_line(net.address(listener))
    while true {
      let connection = Net.accept(listener)?
      scope.spawn(fn() raw(connection))
    }
  })?
}
"#;

// [PRG-16], [PRG-19]
#[test]
fn the_client_on_native_keeps_connections_and_follows_answers_as_fetch_does() {
    let serves = "import std/async with Async\n\
                  import std/http with HttpError, HttpServer, Request, Response\n\
                  import std/http/route\n\
                  import std/net with Connection, Net, NetError\n";
    let serving = same::serving("native_client", &format!("{serves}{RAW}{ROUTE}{SERVE}"), 2);
    let [address, raw] = serving.addresses.as_slice() else {
        panic!("two servers listen");
    };
    let asks = |imports: &str, main: &str| {
        let main = main.replace("ADDRESS", address).replace("RAW", raw);
        format!("import std/http with {imports}\n{SHOWN}{main}")
    };
    let of_both = "Http, HttpError, HttpProblem, Method, Request, Response";
    let printed = same::same_on_both("native_client", &asks(of_both, MAIN));
    let in_parts = asks(
        "Http, HttpError, HttpParts, HttpProblem, Method, Request, Response",
        PARTS,
    );
    let in_parts = same::printed_natively("native_client_parts", &in_parts);
    let last = "in parts, 303: 200 GET /end q=- 0 bytes";
    assert!(
        in_parts.starts_with("in parts, 307: NoAnswer\n") && in_parts.contains(last),
        "{in_parts}"
    );
    follows(&printed);
}

/// What the client prints for the answers that point elsewhere, as `fetch` of Node gives it.
fn follows(printed: &str) {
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
        ],
        "{printed}"
    );
    assert!(
        rest.first()
            .is_some_and(|line| line.contains("authorization -, cookie -, host localhost")),
        "{printed}"
    );
}
/// A server that answers with bodies compressed with gzip, deflate, raw deflate, or with a wrong
/// gzip body, and says which `accept-encoding` the client sent.
const COMPRESSED_SERVER: &str = r#"import std/async with Async
import std/net with Connection, Net, NetError

fn response(path: String) -> Array[u8] {
  if path == "/gzip" {
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: gzip\r\ncontent-length: 25\r\n\r\n"
    let body: Array[u8] = [31, 139, 8, 0, 0, 0, 0, 0, 0, 255, 203, 72, 205, 201, 201, 7, 0, 134, 166, 16, 54, 5, 0, 0, 0]
    head.to_bytes().concat(body)
  } else if path == "/deflate" {
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: deflate\r\ncontent-length: 13\r\n\r\n"
    let body: Array[u8] = [120, 156, 203, 72, 205, 201, 201, 7, 0, 6, 44, 2, 21]
    head.to_bytes().concat(body)
  } else if path == "/raw" {
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: deflate\r\ncontent-length: 7\r\n\r\n"
    let body: Array[u8] = [203, 72, 205, 201, 201, 7, 0]
    head.to_bytes().concat(body)
  } else if path == "/bad-gzip" {
    "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: gzip\r\ncontent-length: 5\r\n\r\nhello".to_bytes()
  } else {
    "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: 5\r\n\r\nhello".to_bytes()
  }
}

fn answer(connection: Connection) -> Unit does Net, Async {
  defer Net.close(connection)
  let _ = answer_one(connection)
}

fn answer_one(connection: local Connection) -> Unit does Net, Fail[NetError] {
  while let Some(line) = net.read_line(connection)? {
    let mut headers: Array[String] = []
    let mut header = net.read_line(connection)?
    while header.is_some() && header != Some("") {
      match header {
        Some(text) => headers = headers.push(text)
        None => ()
      }
      header = net.read_line(connection)?
    }
    let path = line.split(" ").get(1).unwrap_or("")
    if path == "/accept-encoding" {
      let found = headers.find(fn(h) h.starts_with("accept-encoding:")).unwrap_or("none")
      let body = found.strip_prefix("accept-encoding:").unwrap_or("none").trim()
      net.write_text(connection, "HTTP/1.1 200 OK\r\ncontent-length: ${body.to_bytes().len()}\r\n\r\n${body}")?
    } else {
      Net.write(connection, response(path))?
    }
    if path == "/ready" { return }
  }
}
"#;

/// What the client asks it.
const COMPRESSED: &str = r#"import std/http with HttpError, Http, HttpProblem, Response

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
    Unexpected(_) => "Unexpected"
    Unreadable(_) => "Unreadable"
  }
}

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${http.text(response).unwrap_or("?")}"
    Err(error) => kind(error.problem)
  }
}

fn main() -> Unit does Http, Console, Fail[HttpError] {
  let address = "ADDRESS"
  let base = "http://${address}"
  print_line("accept-encoding: ${shown(http.get("${base}/accept-encoding"))}")
  print_line("gzip: ${shown(http.get("${base}/gzip"))}")
  print_line("deflate: ${shown(http.get("${base}/deflate"))}")
  print_line("raw deflate: ${shown(http.get("${base}/raw"))}")
  print_line("bad gzip: ${shown(http.get("${base}/bad-gzip"))}")
}
"#;

/// A key in a header with a name of its own, and what else the request says.
const KEYS: &str = r#"import std/http with Http, Method, Request

fn shown(request: Request) -> String does Http {
  match http.send(request) {
    Ok(response) => http.text(response).unwrap_or("?")
    Err(_) => "no answer"
  }
}

fn main() -> Unit does Http, Console {
  let port = "ADDRESS".split(":").last().unwrap_or("")
  for (status, method) in [("302", Method.Get), ("307", Method.Post), ("303", Method.Post)] {
    for to in ["/end", "http://localhost:${port}/end", "http://localhost:${port}/back"] {
      let url = "http://ADDRESS/${status}?${http.encode_query([("to", to)])}"
      let asked = http.request(method, url).with_text("hello")
        .with_header("X-Api-Key", "secret").with_header("X-Other", "also")
        .with_header("Accept", "text/plain")
      print_line("${status}: ${shown(asked)}")
    }
  }
}
"#;

/// The server of it, whose `/back` points to the first address again.
const KEYS_SERVER: &str = r#"import std/async with Async, Scope
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn answer(address: String, request: Request) -> Response {
  let status: u16 = match http.path(request) {
    "/302" => 302
    "/303" => 303
    "/307" => 307
    "/back" => return http.redirect(307, "http://${address}/end")
    _ => 200
  }
  let shown = fn(name) http.header(request, name).unwrap_or("-")
  let text = "${request.method} ${request.body.len()} ${shown("x-api-key")} ${shown("x-other")} ${shown("accept")}"
  http.response(status, text).with_header("location", http.query(request, "to").unwrap_or("/"))
}

fn main() -> Unit does HttpServer, Async, Console, Fail[HttpError] {
  let server = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(server)
  HttpServer.stop(server)
  async.scope(fn(scope) {
    scope.spawn(fn() http.serve(address, [route.all(fn(request) answer(address, request))])?)
    print_line(address)
  })?
}
"#;

// [PRG-16]
#[test]
fn a_key_in_a_header_goes_only_to_the_server_that_it_is_for() {
    let serving = same::serving("native_keys", KEYS_SERVER, 1);
    let address = serving.addresses.first().expect("the server listens");
    let printed = same::same_on_both("native_keys", &KEYS.replace("ADDRESS", address));
    let lines = |status: &str, asked: &str| {
        let line = |key: &str| format!("{status}: {asked} {key} text/plain\n");
        // Once at another server, the key is gone, also if that one points back.
        format!("{}{}", line("secret also"), line("- -").repeat(2))
    };
    let expected = [
        lines("302", "GET 0"),
        lines("307", "POST 5"),
        lines("303", "GET 0"),
    ];
    assert_eq!(printed, expected.concat());
}

// [PRG-16]
#[test]
fn the_client_sends_accept_encoding_and_decodes_gzip_and_deflate_as_node_does() {
    let printed = same::same_client("native_compressed", COMPRESSED_SERVER, COMPRESSED);
    assert_eq!(
        printed,
        "accept-encoding: 200 gzip, deflate, br, zstd\n\
         gzip: 200 hello\n\
         deflate: 200 hello\n\
         raw deflate: 200 hello\n\
         bad gzip: NoAnswer\n"
    );
}
/// A server that answers with the `user-agent` header that it received, in any case of its name.
const AGENT_SERVER: &str = r#"import std/async with Async
import std/net with Connection, Net, NetError

fn response(path: String) -> Array[u8] {
  if path == "/gzip" {
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: gzip\r\ncontent-length: 25\r\n\r\n"
    let body: Array[u8] = [31, 139, 8, 0, 0, 0, 0, 0, 0, 255, 203, 72, 205, 201, 201, 7, 0, 134, 166, 16, 54, 5, 0, 0, 0]
    head.to_bytes().concat(body)
  } else if path == "/deflate" {
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: deflate\r\ncontent-length: 13\r\n\r\n"
    let body: Array[u8] = [120, 156, 203, 72, 205, 201, 201, 7, 0, 6, 44, 2, 21]
    head.to_bytes().concat(body)
  } else if path == "/raw" {
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: deflate\r\ncontent-length: 7\r\n\r\n"
    let body: Array[u8] = [203, 72, 205, 201, 201, 7, 0]
    head.to_bytes().concat(body)
  } else if path == "/bad-gzip" {
    "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: gzip\r\ncontent-length: 5\r\n\r\nhello".to_bytes()
  } else {
    "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: 5\r\n\r\nhello".to_bytes()
  }
}

fn answer(connection: Connection) -> Unit does Net, Async {
  defer Net.close(connection)
  let _ = answer_one(connection)
}

fn answer_one(connection: local Connection) -> Unit does Net, Fail[NetError] {
  while let Some(line) = net.read_line(connection)? {
    let mut headers: Array[String] = []
    let mut header = net.read_line(connection)?
    while header.is_some() && header != Some("") {
      match header {
        Some(text) => headers = headers.push(text)
        None => ()
      }
      header = net.read_line(connection)?
    }
    let path = line.split(" ").get(1).unwrap_or("")
    if path == "/user-agent" {
      let lowered = headers.map(fn(h) h.to_lower())
      let found = lowered.find(fn(h) h.starts_with("user-agent:")).unwrap_or("none")
      let body = found.strip_prefix("user-agent:").unwrap_or("none").trim()
      net.write_text(connection, "HTTP/1.1 200 OK\r\ncontent-length: ${body.to_bytes().len()}\r\n\r\n${body}")?
    } else {
      Net.write(connection, response(path))?
    }
    if path == "/ready" { return }
  }
}
"#;

/// What the client asks it.
const AGENT: &str = r#"import std/http with HttpError, Http, HttpProblem, Response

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
    Unexpected(_) => "Unexpected"
    Unreadable(_) => "Unreadable"
  }
}

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${http.text(response).unwrap_or("?")}"
    Err(error) => kind(error.problem)
  }
}

fn main() -> Unit does Http, Console, Fail[HttpError] {
  let address = "ADDRESS"
  let base = "http://${address}"
  print_line("default: ${shown(http.get("${base}/user-agent"))}")
  let custom = http.request(Get, "${base}/user-agent").with_header("user-agent", "mine")
  print_line("custom: ${shown(http.send(custom))}")
  let upper = http.request(Get, "${base}/user-agent").with_header("User-Agent", "upper")
  print_line("upper: ${shown(http.send(upper))}")
}
"#;

// [PRG-16]
#[test]
fn the_client_sends_asterion_as_its_user_agent_on_both_targets() {
    let printed = same::same_client("native_agent", AGENT_SERVER, AGENT);
    assert_eq!(
        printed,
        "default: 200 asterion\n\
         custom: 200 mine\n\
         upper: 200 upper\n"
    );
}
/// A server that sorts and answers the headers of each request that it receives.
const HEADERS_SERVER: &str = r#"import std/async with Async
import std/net with Connection, Net, NetError

fn answer(connection: Connection) -> Unit does Net, Async {
  defer Net.close(connection)
  let _ = answer_one(connection)
}

fn answer_one(connection: local Connection) -> Unit does Net, Fail[NetError] {
  while let Some(line) = net.read_line(connection)? {
    let mut headers: Array[String] = []
    let mut length = 0
    let mut header = net.read_line(connection)?
    while header.is_some() && header != Some("") {
      match header {
        Some(text) => {
          headers = headers.push(text)
          if text.to_lower().starts_with("content-length:") {
            let number = text.strip_prefix("content-length:").unwrap_or("0").trim()
            length = match usize.parse(number) {
              Ok(found) => found
              Err(_) => 0
            }
          }
        }
        None => ()
      }
      header = net.read_line(connection)?
    }
    let _ = Net.read(connection, length)?
    let path = line.split(" ").get(1).unwrap_or("")
    let body = headers.map(fn(h) h.to_lower()).filter(fn(h) !h.to_lower().starts_with("sec-fetch-")).sort().join("\n")
    net.write_text(connection, "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: ${body.to_bytes().len()}\r\n\r\n${body}")?
    if path == "/ready" { return }
  }
}
"#;

/// What the client asks it.
const HEADERS: &str = r#"import std/http with HttpError, Http, Response

fn shown(result: Result[Response, HttpError], port: String) -> String {
  match result {
    Ok(response) => http.text(response).unwrap_or("?").replace(port, "PORT")
    Err(error) => error.problem.debug()
  }
}

fn main() -> Unit does Http, Console, Fail[HttpError] {
  let address = "ADDRESS"
  let port = address.split(":").last().unwrap_or("")
  let base = "http://127.0.0.1:${port}"
  print_line("default:")
  print_line(shown(http.get("${base}/headers"), port))
  print_line("upper host:")
  print_line(shown(http.get("http://LOCALHOST:${port}/headers"), port))
  let custom = http.request(Get, "${base}/headers").with_header("accept", "text/plain").with_header("connection", "close")
  print_line("custom:")
  print_line(shown(http.send(custom), port))
  let posted = http.request(Post, "${base}/headers").with_text("hi")
  print_line("post:")
  print_line(shown(http.send(posted), port))
}
"#;

// [PRG-16]
#[test]
fn the_client_sends_the_default_headers_of_fetch_of_node_on_both_targets() {
    let printed = same::same_client("native_headers", HEADERS_SERVER, HEADERS);
    let block = |lines: &[&str]| lines.join("\n");
    let default = block(&[
        "accept-encoding: gzip, deflate, br, zstd",
        "accept-language: *",
        "accept: */*",
        "connection: keep-alive",
        "host: 127.0.0.1:PORT",
        "user-agent: asterion",
    ]);
    let upper = default.replace("127.0.0.1", "localhost");
    let custom = block(&[
        "accept-encoding: gzip, deflate, br, zstd",
        "accept-language: *",
        "accept: text/plain",
        "connection: close",
        "host: 127.0.0.1:PORT",
        "user-agent: asterion",
    ]);
    let posted = format!("{default}\ncontent-length: 2");
    let mut expected =
        format!("default:\n{default}\nupper host:\n{upper}\ncustom:\n{custom}\npost:\n");
    let posted_sorted = posted
        .lines()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join("\n");
    expected.push_str(&posted_sorted);
    expected.push('\n');
    assert_eq!(printed, expected);
}
/// A server that answers with the request line and the headers that it received, in order.
const URLS_SERVER: &str = r#"import std/async with Async
import std/net with Connection, Net, NetError

fn answer(connection: Connection) -> Unit does Net, Async {
  defer Net.close(connection)
  let _ = answer_one(connection)
}

fn answer_one(connection: local Connection) -> Unit does Net, Fail[NetError] {
  while let Some(line) = net.read_line(connection)? {
    let mut headers: Array[String] = []
    let mut header = net.read_line(connection)?
    while header.is_some() && header != Some("") {
      match header {
        Some(text) => headers = headers.push(text.to_lower())
        None => ()
      }
      header = net.read_line(connection)?
    }
    let path = line.split(" ").get(1).unwrap_or("")
    let body = "${line}\n${headers.filter(fn(h) !h.to_lower().starts_with("sec-fetch-")).sort().join("\n")}"
    net.write_text(connection, "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: ${body.to_bytes().len()}\r\n\r\n${body}")?
    if path == "/ready" { return }
  }
}
"#;

/// What the client asks it.
const URLS: &str = r#"import std/http with HttpError, Http, HttpProblem, Response

fn shown(result: Result[Response, HttpError], port: String) -> String {
  match result {
    Ok(response) => http.text(response).unwrap_or("?").replace(port, "PORT")
    Err(error) => kind(error.problem).replace(port, "PORT")
  }
}

fn kind(problem: HttpProblem) -> String {
  match problem {
    BadUrl => "BadUrl"
    Refused(_) => "Refused"
    NameNotFound(_) => "NameNotFound"
    TimedOut(_) => "TimedOut"
    Closed(_) => "Closed"
    NoAnswer(_) => "NoAnswer"
    NotText => "NotText"
    InUse => "InUse"
    NotAllowed => "NotAllowed"
    Unexpected(_) => "Unexpected"
    Unreadable(_) => "Unreadable"
  }
}

fn main() -> Unit does Http, Console, Fail[HttpError] {
  let address = "ADDRESS"
  let port = address.split(":").last().unwrap_or("")
  let base = "http://127.0.0.1:${port}"
  for url in [
    "${base}/x\u{e9}",
    "${base}/a b?q=é#x",
    "${base}/../x/./y",
    "http://ｌｏｃａｌｈｏｓｔ:${port}/echo#frag",
    "http://127.0.0.1:${port}/echo#frag",
  ] {
    print_line("request:")
    print_line(shown(http.get(url), port))
  }
  let credentials = http.get("http://user:pass@127.0.0.1:${port}/echo")
  match credentials {
    Ok(_) => print_line("credentials: ok")
    Err(error) => print_line("credentials: ${kind(error.problem).replace(port, "PORT")}")
  }
}
"#;

// [PRG-16]
#[test]
fn the_client_reads_urls_as_a_browser_does_on_both_targets() {
    let printed = same::same_client("native_urls", URLS_SERVER, URLS);
    let headers = "accept-encoding: gzip, deflate, br, zstd\n\
                   accept-language: *\n\
                   accept: */*\n\
                   connection: keep-alive\n\
                   host: 127.0.0.1:PORT\n\
                   user-agent: asterion";
    let request = |line: &str, host: &str| {
        format!("request:\n{line}\n{}", headers.replace("127.0.0.1", host))
    };
    let mut expected = [
        request("GET /x%C3%A9 HTTP/1.1", "127.0.0.1"),
        request("GET /a%20b?q=%C3%A9 HTTP/1.1", "127.0.0.1"),
        request("GET /x/y HTTP/1.1", "127.0.0.1"),
        request("GET /echo HTTP/1.1", "localhost"),
        request("GET /echo HTTP/1.1", "127.0.0.1"),
    ]
    .join("\n");
    expected.push_str("\ncredentials: NoAnswer\n");
    assert_eq!(printed, expected);
}
/// A server that closes in the middle of a body or sends a header of 20,000 bytes.
const PROBLEMS_SERVER: &str = r#"import std/async with Async
import std/net with Connection, Net, NetError

fn answer(connection: Connection) -> Unit does Net, Async {
  defer Net.close(connection)
  let _ = answer_one(connection)
}

fn answer_one(connection: local Connection) -> Unit does Net, Fail[NetError] {
  while let Some(line) = net.read_line(connection)? {
    let mut header = net.read_line(connection)?
    while header.is_some() && header != Some("") {
      header = net.read_line(connection)?
    }
    let path = line.split(" ").get(1).unwrap_or("")
    if path == "/closemid" {
      net.write_text(connection, "HTTP/1.1 200 OK\r\ncontent-length: 100\r\n\r\n0123456789")?
      return
    } else if path == "/large" {
      let big = "a".repeat(20000)
      net.write_text(connection, "HTTP/1.1 200 OK\r\nx-big: ${big}\r\ncontent-length: 2\r\n\r\nok")?
    } else {
      net.write_text(connection, "HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok")?
    }
    if path == "/ready" { return }
  }
}
"#;

/// What the client asks it.
const PROBLEMS: &str = r#"import std/http with HttpError, Http, HttpProblem

fn kind(problem: HttpProblem) -> String {
  match problem {
    BadUrl => "BadUrl"
    Refused(_) => "Refused"
    NameNotFound(_) => "NameNotFound"
    TimedOut(_) => "TimedOut"
    Closed(_) => "Closed"
    NoAnswer(_) => "NoAnswer"
    NotText => "NotText"
    InUse => "InUse"
    NotAllowed => "NotAllowed"
    Unexpected(_) => "Unexpected"
    Unreadable(_) => "Unreadable"
  }
}

fn main() -> Unit does Http, Console, Fail[HttpError] {
  let address = "ADDRESS"
  let base = "http://${address}"
  http.opened(http.request(Get, "${base}/closemid"), fn(stream) {
    let mut got = 0
    let mut failed = "-"
    let mut done = false
    while !done {
      let step: Result[Array[u8], HttpError] = Http.read(stream, 1000)
      match step {
        Ok(bytes) => {
          if bytes.len() == 0 { done = true } else { got = got + bytes.len() }
        }
        Err(error) => {
          failed = kind(error.problem)
          done = true
        }
      }
    }
    print_line("closemid: ${got} ${failed}")
  })?
  match http.get("${base}/small") {
    Ok(response) => print_line("small: ${response.status}")
    Err(error) => print_line("small: ${kind(error.problem)}")
  }
  match http.get("${base}/large") {
    Ok(_) => print_line("large: ok")
    Err(error) => print_line("large: ${kind(error.problem)}")
  }
}
"#;

// [PRG-16]
#[test]
fn the_client_reports_a_body_cut_short_and_large_headers_as_fetch_does() {
    let printed = same::same_client("native_problems", PROBLEMS_SERVER, PROBLEMS);
    assert_eq!(
        printed,
        "closemid: 10 Closed\n\
         small: 200\n\
         large: NoAnswer\n"
    );
}
/// A server that answers with bodies compressed with gzip, deflate, raw deflate, brotli, zstd, or
/// several of them one after another, in whole or in parts, and says which `accept-encoding` the
/// client sent.
const CODINGS_SERVER: &str = r#"import std/async with Async
import std/time with Duration
import std/net with Connection, Net, NetError

fn body_for(path: String) -> Array[u8] {
  if path == "/gzip" {
    let body: Array[u8] = [31, 139, 8, 0, 0, 0, 0, 0, 0, 3, 203, 72, 205, 201, 201, 7, 0, 134, 166, 16, 54, 5, 0, 0, 0]
    body
  } else if path == "/deflate" {
    let body: Array[u8] = [120, 156, 203, 72, 205, 201, 201, 7, 0, 6, 44, 2, 21]
    body
  } else if path == "/raw" {
    let body: Array[u8] = [203, 72, 205, 201, 201, 7, 0]
    body
  } else if path == "/br" || path == "/parts-br" {
    let body: Array[u8] = [11, 2, 128, 104, 101, 108, 108, 111, 3]
    body
  } else if path == "/zstd" || path == "/parts-zstd" {
    let body: Array[u8] = [40, 181, 47, 253, 32, 5, 41, 0, 0, 104, 101, 108, 108, 111]
    body
  } else if path == "/stacked" || path == "/parts-stacked" {
    let body: Array[u8] = [40, 181, 47, 253, 32, 33, 9, 1, 0, 11, 14, 128, 120, 156, 147, 239, 230, 96, 0, 3, 230, 211, 30, 103, 79, 158, 100, 103, 104, 91, 38, 96, 198, 10, 20, 0, 0, 71, 223, 5, 166, 3]
    body
  } else if path == "/br-gzip" {
    let body: Array[u8] = [31, 139, 8, 0, 0, 0, 0, 0, 0, 3, 227, 102, 106, 200, 72, 205, 201, 201, 103, 6, 0, 219, 78, 75, 80, 9, 0, 0, 0]
    body
  } else {
    "hello".to_bytes()
  }
}

fn coding_for(path: String) -> String {
  if path == "/gzip" {
    "gzip"
  } else if path == "/deflate" || path == "/raw" {
    "deflate"
  } else if path == "/br" || path == "/parts-br" {
    "br"
  } else if path == "/zstd" || path == "/parts-zstd" {
    "zstd"
  } else if path == "/stacked" || path == "/parts-stacked" {
    "gzip, deflate, br, zstd"
  } else if path == "/br-gzip" {
    "br, gzip"
  } else {
    "-"
  }
}

fn head_for(body: Array[u8], coding: String) -> String {
  if coding == "-" {
    "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: ${body.len()}\r\n\r\n"
  } else {
    "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: ${coding}\r\ncontent-length: ${body.len()}\r\n\r\n"
  }
}

fn answer(connection: Connection) -> Unit does Net, Async {
  defer Net.close(connection)
  let _ = answer_one(connection)
}

fn answer_one(connection: local Connection) -> Unit does Net, Async, Fail[NetError] {
  while let Some(line) = net.read_line(connection)? {
    let mut headers: Array[String] = []
    let mut header = net.read_line(connection)?
    while header.is_some() && header != Some("") {
      match header {
        Some(text) => headers = headers.push(text)
        None => ()
      }
      header = net.read_line(connection)?
    }
    let path = line.split(" ").get(1).unwrap_or("")
    if path == "/accept-encoding" {
      let lowered = headers.map(fn(h) h.to_lower())
      let found = lowered.find(fn(h) h.starts_with("accept-encoding:")).unwrap_or("none")
      let value = found.strip_prefix("accept-encoding:").unwrap_or("none").trim()
      net.write_text(connection, "HTTP/1.1 200 OK\r\ncontent-length: ${value.to_bytes().len()}\r\n\r\n${value}")?
    } else {
      let body = body_for(path)
      let head = head_for(body, coding_for(path))
      if path.starts_with("/parts-") {
        net.write_text(connection, head)?
        Net.write(connection, body.slice(0, 2))?
        Async.sleep(Duration.millis(20))
        Net.write(connection, body.slice(2, body.len()))?
      } else {
        Net.write(connection, head.to_bytes().concat(body))?
      }
    }
    if path == "/ready" { return }
  }
}
"#;

/// What the client asks it.
const CODINGS: &str = r#"import std/http with HttpError, Http, HttpProblem, Response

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
    Unexpected(_) => "Unexpected"
    Unreadable(_) => "Unreadable"
  }
}

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${http.text(response).unwrap_or("?")}"
    Err(error) => kind(error.problem)
  }
}

fn main() -> Unit does Http, Console, Fail[HttpError] {
  let address = "ADDRESS"
  let base = "http://${address}"
  print_line("gzip: ${shown(http.get("${base}/gzip"))}")
  print_line("deflate: ${shown(http.get("${base}/deflate"))}")
  print_line("raw deflate: ${shown(http.get("${base}/raw"))}")
  print_line("br: ${shown(http.get("${base}/br"))}")
  print_line("zstd: ${shown(http.get("${base}/zstd"))}")
  print_line("stacked: ${shown(http.get("${base}/stacked"))}")
  print_line("br then gzip: ${shown(http.get("${base}/br-gzip"))}")
  let custom = http.request(Get, "${base}/accept-encoding").with_header("accept-encoding", "gzip, deflate, br, zstd")
  print_line("custom accept-encoding: ${shown(http.send(custom))}")
  for path in ["/parts-br", "/parts-zstd", "/parts-stacked"] {
    http.opened(http.request(Get, "${base}${path}"), fn(stream) {
      let mut text = ""
      let mut part = Http.read(stream, 2)?
      while part.len() > 0 {
        text = "${text}${String.from_bytes(part).unwrap_or("?")}"
        part = Http.read(stream, 2)?
      }
      print_line("${path}: ${http.status(stream)} ${text}")
    })?
  }
}
"#;

// [PRG-16]
#[test]
fn the_client_decodes_brotli_and_zstd_as_fetch_does_on_both_targets() {
    let printed = same::same_client("native_codings", CODINGS_SERVER, CODINGS);
    assert_eq!(
        printed,
        "gzip: 200 hello\n\
         deflate: 200 hello\n\
         raw deflate: 200 hello\n\
         br: 200 hello\n\
         zstd: 200 hello\n\
         stacked: 200 hello\n\
         br then gzip: 200 hello\n\
         custom accept-encoding: 200 gzip, deflate, br, zstd\n\
         /parts-br: 200 hello\n\
         /parts-zstd: 200 hello\n\
         /parts-stacked: 200 hello\n"
    );
}
/// A server that answers with broken or cut-off bodies for each encoding.
const BROKEN_ANSWERS_SERVER: &str = r#"import std/async with Async
import std/net with Connection, Net, NetError

fn body_for(path: String) -> Array[u8] {
  if path == "/cut-gzip" {
    let body: Array[u8] = [31, 139, 8, 0, 0, 0, 0, 0, 0, 3, 203, 72, 205, 201, 201, 7, 0, 134, 166, 16, 54]
    body
  } else if path == "/cut-deflate" {
    let body: Array[u8] = [120, 156, 203, 72, 205, 201, 201, 7, 0]
    body
  } else if path == "/cut-br" {
    let body: Array[u8] = [11, 2, 128, 104, 101]
    body
  } else if path == "/cut-zstd" {
    let body: Array[u8] = [40, 181, 47, 253, 32, 5, 41, 0, 0, 104]
    body
  } else if path == "/ready" {
    "hello".to_bytes()
  } else {
    "hello".to_bytes()
  }
}

fn coding_for(path: String) -> String {
  if path == "/bad-gzip" || path == "/cut-gzip" {
    "gzip"
  } else if path == "/bad-deflate" || path == "/cut-deflate" {
    "deflate"
  } else if path == "/bad-br" || path == "/cut-br" {
    "br"
  } else if path == "/bad-zstd" || path == "/cut-zstd" {
    "zstd"
  } else {
    "-"
  }
}

fn answer(connection: Connection) -> Unit does Net, Async {
  defer Net.close(connection)
  let _ = answer_one(connection)
}

fn answer_one(connection: local Connection) -> Unit does Net, Fail[NetError] {
  while let Some(line) = net.read_line(connection)? {
    let mut header = net.read_line(connection)?
    while header.is_some() && header != Some("") {
      header = net.read_line(connection)?
    }
    let path = line.split(" ").get(1).unwrap_or("")
    let body = body_for(path)
    let coding = coding_for(path)
    let head = if coding == "-" {
      "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: ${body.len()}\r\n\r\n"
    } else {
      "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: ${coding}\r\ncontent-length: ${body.len()}\r\n\r\n"
    }
    Net.write(connection, head.to_bytes().concat(body))?
    if path == "/ready" { return }
  }
}
"#;

/// What the client asks it.
const BROKEN_ANSWERS: &str = r#"import std/http with HttpError, Http, HttpProblem, Response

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
    Unexpected(_) => "Unexpected"
    Unreadable(_) => "Unreadable"
  }
}

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${http.text(response).unwrap_or("?")}"
    Err(error) => kind(error.problem)
  }
}

fn main() -> Unit does Http, Console, Fail[HttpError] {
  let address = "ADDRESS"
  let base = "http://${address}"
  print_line("bad gzip: ${shown(http.get("${base}/bad-gzip"))}")
  print_line("cut gzip: ${shown(http.get("${base}/cut-gzip"))}")
  print_line("bad deflate: ${shown(http.get("${base}/bad-deflate"))}")
  print_line("cut deflate: ${shown(http.get("${base}/cut-deflate"))}")
  print_line("bad br: ${shown(http.get("${base}/bad-br"))}")
  print_line("cut br: ${shown(http.get("${base}/cut-br"))}")
  print_line("bad zstd: ${shown(http.get("${base}/bad-zstd"))}")
  print_line("cut zstd: ${shown(http.get("${base}/cut-zstd"))}")
}
"#;

// [PRG-16]
#[test]
fn the_client_fails_on_broken_and_cut_off_answers_as_it_does_for_gzip() {
    let printed = same::native_client("native_broken", BROKEN_ANSWERS_SERVER, BROKEN_ANSWERS);
    assert_eq!(
        printed,
        "bad gzip: NoAnswer\n\
         cut gzip: NoAnswer\n\
         bad deflate: NoAnswer\n\
         cut deflate: NoAnswer\n\
         bad br: NoAnswer\n\
         cut br: NoAnswer\n\
         bad zstd: NoAnswer\n\
         cut zstd: NoAnswer\n"
    );
}

/// A server that does not answer the first try of a request, whose path ends with the number of the
/// try. For `/busy` it says 503, for `/full` 429, and for `/half` the body ends too early.
const AGAIN_SERVER: &str = r#"import std/async with Async
import std/net with Connection, Net, NetError

fn answer(connection: Connection) -> Unit does Net, Async {
  defer Net.close(connection)
  let _ = answer_one(connection)
}

fn answer_one(connection: local Connection) -> Unit does Net, Fail[NetError] {
  let line = net.read_line(connection)?.unwrap_or("")
  while let Some(header) = net.read_line(connection)? {
    if header.is_empty() { break }
  }

  let path = line.split(" ").get(1).unwrap_or("")
  let answer = if !path.ends_with("/1") {
    "HTTP/1.1 200 OK\r\ncontent-length: 6\r\nconnection: close\r\n\r\n\"done\""
  } else if path.starts_with("/busy") {
    "HTTP/1.1 503 Busy\r\nretry-after: 0\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
  } else if path.starts_with("/full") {
    "HTTP/1.1 429 Full\r\nretry-after: 0\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
  } else if path.starts_with("/half") {
    "HTTP/1.1 200 OK\r\ncontent-length: 6\r\nconnection: close\r\n\r\n\"do"
  } else {
    return
  }
  net.write_text(connection, answer)?
}
"#;

/// What the client sends, and how often.
const AGAIN: &str = r#"import std/async with Async
import std/time with Duration
import std/http with Http, HttpError, Method, Request
import std/http/client with Client

fn ask(server: Client, name: String, method: Method, headers: fn(Request) -> Request) -> Unit does Http, Async, Console {
  let mut number = 0
  let answer: Result[String, HttpError] = async.retry(first: Duration.millis(1)) {
    number += 1
    server.ask(headers(http.request(method, "/${name}/${number}")))?
  }
  let ended = match answer {
    Ok(text) => text
    Err(error) => "failed, and it can work later: ${error.is_temporary()}"
  }
  print_line("${method.debug()} ${name}: ${number}, ${ended}")
}

fn main() -> Unit does Http, Async, Console {
  let server = client.at("http://ADDRESS")
  let plain = fn(request: Request) request
  let with_key = fn(request: Request) request.with_header("Idempotency-Key", "order-7")
  for name in ["lost", "half", "busy", "full"] {
    ask(server, name, Get, plain)
    ask(server, name, Put, plain)
    ask(server, name, Delete, plain)
    ask(server, name, Post, plain)
    ask(server, name, Patch, plain)
    ask(server, name, Post, with_key)
  }
}
"#;

// [PRG-152]
#[test]
fn a_request_is_sent_again_if_the_server_did_not_take_it_or_twice_is_the_same_as_once() {
    let printed = same::same_client("requests_again", AGAIN_SERVER, AGAIN);
    assert_eq!(
        printed,
        "Get lost: 2, done\n\
         Put lost: 2, done\n\
         Delete lost: 2, done\n\
         Post lost: 1, failed, and it can work later: true\n\
         Patch lost: 1, failed, and it can work later: true\n\
         Post lost: 2, done\n\
         Get half: 2, done\n\
         Put half: 2, done\n\
         Delete half: 2, done\n\
         Post half: 1, failed, and it can work later: true\n\
         Patch half: 1, failed, and it can work later: true\n\
         Post half: 2, done\n\
         Get busy: 2, done\n\
         Put busy: 2, done\n\
         Delete busy: 2, done\n\
         Post busy: 1, failed, and it can work later: true\n\
         Patch busy: 1, failed, and it can work later: true\n\
         Post busy: 2, done\n\
         Get full: 2, done\n\
         Put full: 2, done\n\
         Delete full: 2, done\n\
         Post full: 2, done\n\
         Patch full: 2, done\n\
         Post full: 2, done\n"
    );
}
