//! The files of a page: `http.file` answers them with their type, etags, 304, and no path out of
//! the folder, on both targets.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::Output;

use crate::files::conformance::same;

const PAGE: &str = r#"import std/async with Async
import std/clock with Duration
import std/files with Files
import std/http with Http, HttpError, HttpParts, HttpServer, Response
import std/http/route

fn show(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${http.header(response, "content-type").unwrap_or("-")} ${if response.status == 304 { "-" } else { http.header(response, "content-length").unwrap_or("-") }} ${response.body.len()} ${http.header(response, "etag").is_some()}"
    Err(error) => error.problem.debug()
  }
}

fn main() -> Unit does Http, Files, HttpParts, HttpServer, Async, Console, Fail[HttpError] {
  let ended = try async.scope(fn(scope) {
    let server = HttpServer.listen("127.0.0.1:0")
    let base = "http://${http.address(server)}"
    HttpServer.stop(server)
    async.start(scope, fn() http.serve(base.strip_prefix("http://").unwrap_or(""), [route.all(fn(request) files.page("public", request)).in_parts()]))
    let mut root = try http.get("${base}/")
    while root.is_err() {
      Async.sleep(Duration.millis(10))
      root = try http.get("${base}/")
    }
    let tag = match root {
      Ok(response) => http.header(response, "etag").unwrap_or("")
      Err(_) => ""
    }
    print_line(show(root))
    print_line(show(try http.send(http.request(Head, "${base}/"))))
    print_line(show(try http.get("${base}/dist/main.js")))
    print_line(show(try http.get("${base}/data.json?x=1")))
    print_line(show(try http.get("${base}/big.txt")))
    print_line(show(try http.get("${base}/missing")))
    print_line(show(try http.get("${base}/.hidden")))
    print_line(show(try http.get("${base}/link.txt")))
    print_line(show(try http.get("${base}/dirlink/inside.txt")))
    print_line(show(try http.get("${base}/sub")))
    print_line(show(try http.send(http.request(Post, "${base}/"))))
    print_line(show(try http.send(http.request(Get, "${base}/").with_header("if-none-match", tag))))
    print_line("${files.file_path("/").debug()} ${files.file_path("/../secret").debug()} ${files.file_path("/%2e%2e/secret").debug()} ${files.file_path("/%2fsecret").debug()} ${files.file_path("/.hidden").debug()} ${files.file_path("/dist/main.js").debug()}")
    match root {
      Ok(response) => print_line((try response.text()).unwrap_or("-").trim())
      Err(_) => print_line("-")
    }
    Fail.raise(HttpError { url: "the end", problem: BadUrl })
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
fn the_files_of_a_page_are_the_same_on_both_targets() {
    let javascript = same::run(&page_package("page_files_javascript"), &[]);
    let native = same::run(&page_package("page_files_native"), &["--target", "native"]);
    let printed = |output: &Output| String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(printed(&native), printed(&javascript));
    assert_eq!(native.status.code(), Some(0));
    assert_eq!(javascript.status.code(), Some(0));
    assert_eq!(
        printed(&javascript),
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
