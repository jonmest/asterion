//! The files of a page: `http.file` answers them with their type, etags, 304, and no path out of
//! the folder, on both targets.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use crate::files::conformance::same;

const PAGE: &str = r#"import std/async with Async
import std/clock with Duration
import std/files with Files
import std/net/http with Http, HttpError, HttpServer, HttpStream, Request, Response, Route
import std/net/http/static

fn show(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${response.header("content-type").unwrap_or("-")} ${if response.status == 304 { "-" } else { response.header("content-length").unwrap_or("-") }} ${response.body.len()} ${response.header("etag").is_some()}"
    Err(error) => error.problem.debug()
  }
}

fn main() -> Unit does Http, Files, HttpStream, HttpServer, Async, Console, Fail[HttpError] {
  let ended = async.scope(fn(scope) {
    let server = HttpServer.listen("127.0.0.1:0")?
    let base = "http://${http.address(server)}"
    HttpServer.stop(server)
    scope.spawn(fn() HttpServer.serve(base.strip_prefix("http://").unwrap_or(""), [Route.all(fn(request) static.page("public", request)?).streamed()])?)
    let mut root = Http.get("${base}/")
    while root.is_err() {
      Async.sleep(Duration.millis(10))
      root = Http.get("${base}/")
    }
    let tag = match root {
      Ok(response) => response.header("etag").unwrap_or("")
      Err(_) => ""
    }
    print_line(show(root))
    print_line(show(Http.send(Request.new(Head, "${base}/"))))
    print_line(show(Http.get("${base}/dist/main.js")))
    print_line(show(Http.get("${base}/data.json?x=1")))
    print_line(show(Http.get("${base}/big.txt")))
    print_line(show(Http.get("${base}/missing")))
    print_line(show(Http.get("${base}/.hidden")))
    print_line(show(Http.get("${base}/link.txt")))
    print_line(show(Http.get("${base}/dirlink/inside.txt")))
    print_line(show(Http.get("${base}/sub")))
    print_line(show(Http.send(Request.new(Post, "${base}/"))))
    print_line(show(Http.send(Request.new(Get, "${base}/").with_header("if-none-match", tag))))
    print_line("${static.file_path("/").debug()} ${static.file_path("/../secret").debug()} ${static.file_path("/%2e%2e/secret").debug()} ${static.file_path("/%2fsecret").debug()} ${static.file_path("/.hidden").debug()} ${static.file_path("/dist/main.js").debug()}")
    match root {
      Ok(response) => print_line(response.read_text().unwrap_or("-").trim())
      Err(_) => print_line("-")
    }
    Fail.raise(HttpError { url: "the end", problem: BadUrl, repeatable: false })
  })
  print_line(ended.map_err(fn(error) error.url).debug())
}
"#;

/// The files in `work/public` of a new package.
fn page_package(name: &str) -> PathBuf {
    let place = same::package(name, PAGE);
    let public = place.join("work/public");
    fs::create_dir_all(public.join("dist")).unwrap();
    fs::create_dir_all(public.join("sub")).unwrap();
    fs::write(public.join("index.html"), "page\n").unwrap();
    fs::write(public.join("dist/main.js"), "start()").unwrap();
    fs::write(public.join("data.json"), "{}").unwrap();
    fs::write(public.join("secret.txt"), "secret").unwrap();
    fs::write(public.join(".hidden"), "hidden").unwrap();
    fs::write(public.join("big.txt"), "a".repeat(200_000)).unwrap();
    fs::write(public.join("sub/inside.txt"), "inside").unwrap();
    symlink("secret.txt", public.join("link.txt")).unwrap();
    symlink("sub", public.join("dirlink")).unwrap();
    place
}

// [PRG-18]
#[test]
fn the_files_of_a_page_have_their_types_and_hidden_ones_are_not_sent() {
    let native = same::run(&page_package("page_files"), &["--target", "native"]);
    assert_eq!(native.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&native.stdout),
        "200 text/html; charset=utf-8 5 5 true\n\
         200 text/html; charset=utf-8 5 0 true\n\
         200 text/javascript; charset=utf-8 7 7 true\n\
         200 application/json 2 2 true\n\
         200 text/plain; charset=utf-8 200000 200000 true\n\
         404 text/plain; charset=utf-8 9 9 false\n\
         404 text/plain; charset=utf-8 9 9 false\n\
         404 text/plain; charset=utf-8 9 9 false\n\
         404 text/plain; charset=utf-8 9 9 false\n\
         404 text/plain; charset=utf-8 9 9 false\n\
         405 text/plain; charset=utf-8 18 18 false\n\
         304 text/html; charset=utf-8 - 0 true\n\
         Some(\"index.html\") None None None None Some(\"dist/main.js\")\n\
         page\n\
         Err(\"the end\")\n"
    );
}
