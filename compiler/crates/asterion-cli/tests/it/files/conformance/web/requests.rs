//! Requests and answers of real servers that the routes of a program answer (PRG-61, PRG-62): parts of
//! files, forms with files, bodies that are too large, cookies, answers that point elsewhere, and answers in a smaller form.

use std::fs;

use crate::files::conformance::same;

/// A server, and a client in the same program that prints what it gets.
const PROGRAM: &str = r#"import std/async with Async
import std/clock with Duration
import std/files with Files
import std/http with Http, HttpError, HttpParts, HttpServer, Refusal, Request, Response, Route
import std/http/around
import std/http/form
import std/http/route

type Entry = { name: String, tags: Array[String] } deriving (Codec)

fn upload(request: Request) -> Response does HttpParts, Fail[HttpError], Fail[Refusal] {
  let mut seen: Array[(String, Option[String], usize)] = []
  http.each_part(request, { form.limits() with file: 1000000 }, fn(part, next) {
    let mut size = 0
    let mut some = next()
    while !some.is_empty() {
      size = size + some.len()
      some = next()
    }
    seen = seen.push((part.name, part.file, size))
  })
  http.json(200, seen)
}

fn routes() -> Array[Route[(Async, Files, HttpParts)]] {
  [
    route.files("/files", "public"),
    route.post("/upload", upload).in_parts(),
    route.post("/entries", fn(request) {
      let entry: Entry = request.read_json()
      http.json(201, entry)
    }),
    route.get("/away", fn(_) http.redirect(302, "/login")),
    route.get("/login", fn(request) {
      let name = request.cookie("name").unwrap_or("nobody")
      http.response(200, "hello ${name}").with_cookie(http.new_cookie("name", "Ada; L"))
    }),
    route.get("/parts", fn(_) http.response_stream(200, [], fn(out) out.write_text("in parts"))),
  ]
    |> route.around_all(fn(_, next) around.safe_headers(next))
}

fn shown(request: Request, names: Array[String]) -> String does Http {
  match try http.send(request) {
    Ok(response) => {
      let headers = names.map(fn(name) response.header(name).unwrap_or("-")).join(" ")
      let text = String.from_bytes(response.body).unwrap_or("?")
      let text = if text.byte_len() > 200 { "${text.byte_len()} bytes" } else { text }
      "${response.status} ${headers} ${text}"
    }
    Err(error) => error.problem.debug()
  }
}

fn main() -> Unit does Http, Files, HttpParts, HttpServer, Async, Console, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  let base = "http://${address}"
  let ended: Result[Unit, HttpError] = try async.scope(fn(scope) {
    scope.start { http.serve(address, routes()) }
    while (try http.get("${base}/login")).is_err() { Async.sleep(Duration.millis(10)) }
    let asking = fn(range: String) {
      let request = http.request(Get, "${base}/files/text.txt").with_header("range", range)
      print_line(shown(request, ["content-range", "accept-ranges"]))
    }
    asking("bytes=2-4")
    asking("bytes=7-")
    asking("bytes=-2")
    asking("bytes=0-1,3-4")
    asking("bytes=20-")
    let old = http.request(Get, "${base}/files/text.txt").with_header("range", "bytes=2-4")
    print_line(shown(old.with_header("if-range", "\"old\""), []))
    print_line(shown(http.request(Head, "${base}/files/text.txt"), ["content-length"]))
    let file = "x".repeat(600000).to_bytes()
    let parts = [form.text("title", "tea"), form.file("photo", "../a.png", "image/png", file)]
    print_line(shown(http.request(Post, "${base}/upload").with_form_parts(parts), []))
    let twice = [form.file("a", "a", "b", file.concat(file))]
    print_line(shown(http.request(Post, "${base}/upload").with_form_parts(twice), []))
    let entry = Entry { name: "x".repeat(2500000), tags: [] }
    print_line(shown(http.request(Post, "${base}/entries").with_json(entry), ["content-type"]))
    print_line(shown(http.request(Post, "${base}/entries").with_text("{}"), []))
    print_line(shown(http.request(Get, "${base}/away"), ["set-cookie"]))
    let stay = http.request(Get, "${base}/away").without_redirects()
    print_line(shown(stay.with_header("cookie", "name=Bo"), ["location", "x-frame-options"]))
    print_line(shown(http.request(Get, "${base}/parts"), ["x-frame-options"]))
    print_line(shown(http.request(Head, "${base}/parts"), ["x-frame-options"]))
    print_line(shown(http.request(Delete, "${base}/away"), ["allow", "x-frame-options"]))
    Fail.raise(HttpError { url: "the end", problem: BadUrl })
  })
  print_line(ended.map_err(fn(error) error.url).debug())
}
"#;

// [PRG-61], [PRG-62]
#[test]
fn routes_answer_requests_over_a_network_on_both_targets() {
    let place = same::package("web_requests", PROGRAM);
    let public = place.join("work/public");
    fs::create_dir_all(&public).unwrap();
    fs::write(public.join("text.txt"), "0123456789").unwrap();
    let javascript = same::run(&place, &[]);
    let native = same::run(&place, &["--target", "native"]);
    let printed = String::from_utf8_lossy(&native.stdout).into_owned();
    assert_eq!(printed, String::from_utf8_lossy(&javascript.stdout));
    let expected = [
        "206 bytes 2-4/10 bytes 234",
        "206 bytes 7-9/10 bytes 789",
        "206 bytes 8-9/10 bytes 89",
        "200 - bytes 0123456789",
        "416 bytes */10 - the file does not have these bytes",
        "200  0123456789",
        "200 10 ",
        r#"200  [["title",null,3],["photo","a.png",600000]]"#,
        r#"413  {"title":"Content Too Large","status":413,"detail":"the form is too large: `a` has more than 1000000 bytes"}"#,
        r#"413 application/problem+json {"title":"Content Too Large","status":413,"detail":"the body has more than 2097152 bytes"}"#,
        r#"415  {"title":"Unsupported Media Type","status":415,"detail":"the body has to be JSON, with the header `content-type: application/json`"}"#,
        "200 name=Ada%3B%20L; Path=/; SameSite=Lax; Secure; HttpOnly hello nobody",
        "302 /login SAMEORIGIN ",
        "200 SAMEORIGIN in parts",
        "200 SAMEORIGIN ",
        r#"405 GET, HEAD, OPTIONS SAMEORIGIN {"title":"Method Not Allowed","status":405,"detail":"`DELETE` is not a method of this address"}"#,
        "Err(\"the end\")",
    ];
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(
        lines,
        expected,
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
}

/// A server whose answers are packed, and a client that says what came. The last route breaks off.
const PACKED: &str = r#"import std/async with Async
import std/clock with Duration
import std/files with Files
import std/http with Header, Http, HttpError, HttpParts, HttpServer, Method, Route
import std/http/around
import std/http/events
import std/http/route

fn routes() -> Array[Route[(Files, HttpParts)]] {
  let routes: Array[Route[(Files, HttpParts)]] = [
    route.files("/files", "public"),
    route.get("/json", fn(_) http.json(200, "x".repeat(5000))),
    route.get("/events", fn(_) events.response(fn(send) send(events.json("x".repeat(5000))))),
    route.get("/broken", fn(_) {
      let headers = [
        Header { name: "content-type", value: "text/plain" },
        Header { name: "content-length", value: "5000" },
      ]
      http.response_stream(200, headers, fn(out) {
        out.write_text("x".repeat(3000))
        Fail.raise(HttpError { url: "the source", problem: NotText })
      })
    }),
  ]
  routes |> route.around_all(fn(request, next) {
    with around.packed(request)
    next()
  })
}

fn main() -> Unit does Http, Files, HttpParts, HttpServer, Async, Console, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  let base = "http://${address}"
  let ask = fn(method: Method, path: String) {
    match try http.send(http.request(method, "${base}${path}")) {
      Ok(got) => {
        let text = String.from_bytes(got.body).unwrap_or("?")
        let is_right = text == "x".repeat(5000)
        let form = got.header("content-encoding").unwrap_or("-")
        let length = got.header("content-length").unwrap_or("-")
        let tag = got.header("etag").map(fn(tag) tag.starts_with("W/\""))
        print_line("${path} ${got.status} ${form} ${length} ${tag.debug()} ${is_right}")
      }
      Err(_) => print_line("${path} broke")
    }
  }
  let ended: Result[Unit, HttpError] = try async.scope(fn(scope) {
    scope.start { http.serve(address, routes()) }
    while (try http.get("${base}/json")).is_err() { Async.sleep(Duration.millis(10)) }
    ask(Get, "/json")
    ask(Get, "/files/text.txt")
    ask(Head, "/files/text.txt")
    ask(Get, "/files/photo.png")
    ask(Get, "/events")
    ask(Get, "/broken")
    ask(Get, "/json")
    Fail.raise(HttpError { url: "the end", problem: BadUrl })
  })
  print_line(ended.map_err(fn(error) error.url).debug())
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
    let native = same::run(&place, &["--target", "native"]);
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
        "Err(\"the end\")",
    ];
    assert_eq!(printed.lines().collect::<Vec<_>>(), expected, "{problems}");
}
