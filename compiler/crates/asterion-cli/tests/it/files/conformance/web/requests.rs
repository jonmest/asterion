//! Requests and answers of real servers that the routes of a program answer (PRG-61, PRG-62): parts of
//! files, forms with files, bodies that are too large, cookies, answers that point elsewhere, and answers in a smaller form.

use std::fs;

use crate::files::conformance::same;

/// A server, and a client in the same program that prints what it gets.
const PROGRAM: &str = r#"import std/encoding (Codec)
import std/async (Async)
import std/net/http (Client, Cookie, Http, HttpStream, Refusal, Request, Response, Route)
import std/net/http/around
import std/net/http/static
import std/net/http/upload
import std/observe/log
import std/system/files (Files)

type Entry = { name: String, tags: Array[String] } deriving (Codec)

fn uploaded(request: Request) -> Response does HttpStream, Fail[Refusal] {
  let mut seen: Array[(String, Option[String], usize)] = []
  for (part, content) in upload.parts(request, most_file_bytes: 1000000)? {
    let mut size: usize = 0
    for bytes in content? { size += bytes.len() }
    seen = seen.push((part.name, part.file, size))
  }
  http.json(seen)
}

fn routes() -> Array[Route[(Async, Files, HttpStream)]] {
  let routes = [
    static.files("/files", "public"),
    Route.post("/upload", uploaded).streamed(),
    Route.post("/entries", fn(request) {
      let entry: Entry = request.read_json()?
      http.json(entry, status: 201)
    }),
    Route.get("/away", fn(_) http.redirect("/login", status: 302)),
    Route.get("/login", fn(request) {
      let name = request.cookie("name").unwrap_or("nobody")
      http.text("hello ${name}").with_cookie(Cookie.new("name", "Ada; L"))
    }),
    Route.get("/parts", fn(_) http.stream_answer("text/plain", fn(out) out.write_text("in parts"))),
  ]
  Route.around_all(routes, fn(_, next) around.secure_headers(next)?)
}

fn described(response: Response, names: Array[String]) -> String {
  let headers = names.map(fn(name) response.header(name).unwrap_or("-")).join(" ")
  let text = String.from_bytes(response.body).unwrap_or("?")
  let text = if text.byte_len() > 200 { "${text.byte_len()} bytes" } else { text }
  "${response.status} ${headers} ${text}"
}

fn shown(request: Request, names: Array[String]) -> String does Http {
  match http.send(request) {
    Ok(response) => described(response, names)
    Err({ problem: Status(response), .. }) => described(response, names)
    Err(error) => error.problem.debug()
  }
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  with base = http.served(fn() http.serve("127.0.0.1:0", http.routed(routes()))?)?
  let asking = fn(range: String) {
    let request = Request.new(Get, "${base}/files/text.txt").with_header("range", range)
    print_line(shown(request, ["content-range", "accept-ranges"]))
  }
  asking("bytes=2-4")
  asking("bytes=7-")
  asking("bytes=-2")
  asking("bytes=0-1,3-4")
  asking("bytes=20-")
  let old = Request.new(Get, "${base}/files/text.txt").with_header("range", "bytes=2-4")
  print_line(shown(old.with_header("if-range", "\"old\""), []))
  print_line(shown(Request.new(Head, "${base}/files/text.txt"), ["content-length"]))
  let file = "x".repeat(600000).to_bytes()
  let parts = [upload.text("title", "tea"), upload.file("photo", "../a.png", "image/png", file)]
  print_line(shown(upload.with_files(Request.new(Post, "${base}/upload"), parts), []))
  let twice = [upload.file("a", "a", "b", file.concat(file))]
  print_line(shown(upload.with_files(Request.new(Post, "${base}/upload"), twice), []))
  let entry = Entry { name: "x".repeat(2500000), tags: [] }
  print_line(shown(Request.new(Post, "${base}/entries").with_json(entry), ["content-type"]))
  print_line(shown(Request.new(Post, "${base}/entries").with_body("{}".to_bytes(), "text/plain; charset=utf-8"), []))
  print_line(shown(Request.new(Get, "${base}/away"), ["set-cookie"]))
  let away = Client.new(base, follows_redirects: false).get("/away")?
  print_line("${away.status} ${away.header("location").debug()} ${away.header("x-frame-options").debug()}")
  print_line(shown(Request.new(Get, "${base}/parts"), ["x-frame-options"]))
  print_line(shown(Request.new(Head, "${base}/parts"), ["x-frame-options"]))
  print_line(shown(Request.new(Delete, "${base}/away"), ["allow", "x-frame-options"]))
}
"#;

// [PRG-61], [PRG-62]
#[test]
fn routes_answer_requests_over_a_network() {
    let place = same::package("web_requests", PROGRAM);
    let public = place.join("work/public");
    fs::create_dir_all(&public).unwrap();
    fs::write(public.join("text.txt"), "0123456789").unwrap();
    let native = same::run(&place, &[]);
    let printed = String::from_utf8_lossy(&native.stdout).into_owned();
    let expected = [
        "206 bytes 2-4/10 bytes 234",
        "206 bytes 7-9/10 bytes 789",
        "206 bytes 8-9/10 bytes 89",
        "200 - bytes 0123456789",
        r#"416 bytes */10 - {"title":"Range Not Satisfiable","status":416,"detail":"the file is shorter than the part that was asked for"}"#,
        "200  0123456789",
        "200 10 ",
        r#"200  [["title",null,3],["photo","a.png",600000]]"#,
        r#"413  {"title":"Content Too Large","status":413,"detail":"the form is too large: `a` has more than 1000000 bytes"}"#,
        r#"413 application/problem+json {"title":"Content Too Large","status":413,"detail":"the body has more than 2097152 bytes"}"#,
        r#"415  {"title":"Unsupported Media Type","status":415,"detail":"the body has to be JSON, with the header `content-type: application/json`"}"#,
        "200 name=Ada%3B%20L; Path=/; SameSite=Lax; Secure; HttpOnly hello nobody",
        "302 Some(\"/login\") Some(\"SAMEORIGIN\")",
        "200 SAMEORIGIN in parts",
        "200 SAMEORIGIN ",
        r#"405 GET, HEAD, OPTIONS SAMEORIGIN {"title":"Method Not Allowed","status":405,"detail":"`DELETE` is not a method of this address"}"#,
    ];
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(
        lines,
        expected,
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
}

/// A server whose answers are packed, and a client that says what came. The last route breaks off. The client of
/// the library leaves out the headers about a packed body that it unpacked, so they come from the connection.
const PACKED: &str = r#"import std/async (Async)
import std/core/stream (Stream)
import std/net/http (Header, HttpStream, Method, Request, Route)
import std/net/http/around
import std/net/http/events
import std/net/http/static
import std/net/tcp
import std/observe/log
import std/system/files (Files)
import std/time (Duration)

fn routes() -> Array[Route[(Async, Files, HttpStream)]] {
  let routes: Array[Route[(Async, Files, HttpStream)]] = [
    static.files("/files", "public"),
    Route.get("/json", fn(_) http.json("x".repeat(5000))),
    Route.get("/events", fn(_) events.answer(Stream.from_items([events.json("x".repeat(5000))]))),
    Route.get("/broken", fn(_) {
      let headers = [Header { name: "content-length", value: "5000" }]
      http.stream_answer("text/plain", headers:, body: fn(out) {
        out.write_text("x".repeat(3000))
        Fail.raise("the source broke")
      })?
    }),
  ]
  Route.around_all(routes, fn(request, next) {
    with around.compressed(request)
    next()?
  })
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  with base = http.served(fn() http.serve("127.0.0.1:0", http.routed(routes()))?)?
  let sent = fn(method: Method, path: String) {
    let connection = tcp.open(base.strip_prefix("http://").unwrap_or(""))?
    defer connection.close()
    let more = "host: a\r\naccept-encoding: br\r\nconnection: close"
    connection.write_text("${method} ${path} HTTP/1.1\r\n${more}\r\n\r\n")?
    let mut found: Map[String, String] = Map.new()
    while let Some(line) = connection.read_line()? {
      let Some((name, value)) = line.split_once(": ") else {
        if line.is_empty() { break }
        continue
      }
      found = found.insert(name, value)
    }
    found
  }
  let ask = fn(method: Method, path: String) {
    match http.send(Request.new(method, "${base}${path}")) {
      Ok(got) => {
        let text = String.from_bytes(got.body).unwrap_or("?")
        let is_right = text == "x".repeat(5000)
        assert(got.header("content-encoding") == None)
        let way = sent(method, path).expect("the same answer again")
        let form = way.get_or("content-encoding", "-")
        let length = way.get_or("content-length", "-")
        let tag = got.header("etag").map(fn(tag) tag.starts_with("W/\""))
        print_line("${path} ${got.status} ${form} ${length} ${tag.debug()} ${is_right}")
      }
      Err(_) => print_line("${path} broke")
    }
  }
  ask(Get, "/json")
  ask(Get, "/files/text.txt")
  ask(Head, "/files/text.txt")
  ask(Get, "/files/photo.png")
  ask(Get, "/events")
  ask(Get, "/broken")
  ask(Get, "/json")
}
"#;

// [PRG-61]
#[test]
fn answers_go_over_a_network_in_a_smaller_form() {
    let place = same::package("web_packed", PACKED);
    let public = place.join("work/public");
    fs::create_dir_all(&public).unwrap();
    fs::write(public.join("text.txt"), "x".repeat(5000)).unwrap();
    fs::write(public.join("photo.png"), "x".repeat(5000)).unwrap();
    let native = same::run(&place, &[]);
    let printed = String::from_utf8_lossy(&native.stdout).into_owned();
    let problems = String::from_utf8_lossy(&native.stderr);
    let expected = [
        "/json 200 br 15 None false",
        "/files/text.txt 200 br 13 Some(true) true",
        "/files/text.txt 200 - - Some(true) false",
        "/files/photo.png 200 - 5000 Some(false) true",
        "/events 200 - - None false",
        "/broken broke",
        "/json 200 br 15 None false",
    ];
    assert_eq!(printed.lines().collect::<Vec<_>>(), expected, "{problems}");
}

/// A service whose answers are those of another one, some with another body, and what comes over one connection.
const PASSED_ON: &str = r#"import std/async (Async)
import std/net/http (Http, HttpError, HttpStream, Response, Route)
import std/net/http/around
import std/net/tcp
import std/observe/log

fn first() -> Array[Route[(Async, HttpStream)]] {
  [Route.get("/text", fn(_) http.text("tea ".repeat(500)))] |> Route.around(_, fn(request, next) {
    with around.compressed(request)
    next()?
  })
}

fn second(first: String) -> Array[Route[(Http, HttpStream)]] {
  let text = fn() -> Response does Http, Fail[HttpError] { http.get("${first}/text")? }
  [
    Route.get("/same", fn(_) text()?),
    Route.get("/shorter", fn(_) { { ..text()?, body: "cake".to_bytes() } }),
    Route.get("/wrong", fn(_) http.text("cake").with_header("content-length", "2")),
    Route.get("/chunks", fn(_) http.text("cake").with_header("transfer-encoding", "chunked")),
    Route.get("/known", fn(_) http.empty(status: 304).with_header("content-length", "9")),
    Route.get("/early", fn(_) http.empty(status: 103)),
    Route.get("/last", fn(_) http.text("the end")),
  ]
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  with first = http.served(fn() http.serve("127.0.0.1:0", http.routed(first()))?)?
  with url = http.served(fn() http.serve("127.0.0.1:0", http.routed(second(first)))?)?
  let connection = tcp.open(url.strip_prefix("http://").unwrap_or(""))?
  defer connection.close()
  for path in ["same", "shorter", "wrong", "chunks", "known", "early", "last"] {
    connection.write_text("GET /${path} HTTP/1.1\r\nhost: a\r\n\r\n")?
    let status = connection.read_line()?.unwrap_or("-")
    let mut length = "-"
    let mut others: Array[String] = []
    while let Some(line) = connection.read_line()? {
      if line.is_empty() { break }
      match line.split_once(": ") {
        Some(("content-length", value)) => length = value
        Some((name, _)) if name.ends_with("-encoding") => others = others.push(line)
        _ => ()
      }
    }
    let left: usize = usize.parse(length).unwrap_or(0)
    let mut body: Array[u8] = []
    while body.len() < left { body = body.concat(connection.read(most_bytes: left - body.len())?) }
    let text = String.from_bytes(body).unwrap_or("?")
    print_line("${path}: ${status} ${length} ${others.join(" ")} ${text.take(8)}")
  }
}
"#;

// [PRG-16], [PRG-18]
#[test]
fn an_answer_of_another_service_is_passed_on_with_its_right_length() {
    let place = same::package("web_passed_on", PASSED_ON);
    let native = same::run(&place, &[]);
    let printed = String::from_utf8_lossy(&native.stdout).into_owned();
    let problems = String::from_utf8_lossy(&native.stderr);
    let expected = [
        "same: HTTP/1.1 200 OK 2000  tea tea ",
        "shorter: HTTP/1.1 200 OK 4  cake",
        "wrong: HTTP/1.1 200 OK 4  cake",
        "chunks: HTTP/1.1 200 OK 4  cake",
        "known: HTTP/1.1 304 Not Modified -  ",
        "early: HTTP/1.1 500 Internal Server Error 98  {\"title\"",
        "last: HTTP/1.1 200 OK 7  the end",
    ];
    assert_eq!(printed.lines().collect::<Vec<_>>(), expected, "{problems}");
    let said = "ERROR answer not sent method=GET path=/early status=500 failure=\"there is no status 103\"";
    assert!(problems.contains(said), "{problems}");
}
