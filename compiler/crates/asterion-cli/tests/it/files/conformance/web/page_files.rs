//! The files of a page: `static.files` answers them with their type, etags, 304, and no path out of
//! the folder.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use crate::files::conformance::same;

const PAGE: &str = r#"import std/net/http with Client, HttpError, HttpServer, Request, Response
import std/net/http/static

fn show(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${response.header("content-type").unwrap_or("-")} ${if response.status == 304 { "-" } else { response.header("content-length").unwrap_or("-") }} ${response.body.len()} ${response.header("etag").is_some()}"
    Err({ problem: Status(response), .. }) => show(Ok(response))
    Err(error) => error.problem.debug()
  }
}

fn main() {
  with base = http.served(fn() HttpServer.serve("127.0.0.1:0", [static.files("/", "public")])?)?
  let client = Client.new(base)
  let tag = client.get("/")?.header("etag").unwrap_or("")
  let ask = fn(request: Request) print_line(show(client.send(request)))
  for path in [
    "/",
    "/dist/main.js",
    "/data.json?x=1",
    "/big.txt",
    "/missing",
    "/.hidden",
    "/link.txt",
    "/dirlink/inside.txt",
    "/sub",
    "/sub/",
    "/%2Ehidden",
    "/sub%2Finside.txt",
    "/sub%5Cinside.txt",
    "/index.html%00.txt",
    "//index.html",
  ] { ask(Request.new(Get, path)) }
  ask(Request.new(Head, "/"))
  ask(Request.new(Post, "/"))
  ask(Request.new(Get, "/").with_header("if-none-match", tag))
  ask(Request.new(Get, "/").with_header("if-none-match", "\"other\", ${tag}"))
  ask(Request.new(Get, "/").with_header("if-none-match", "\"other\""))
  print_line(client.get("/")?.read_text()?.trim())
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

// [PRG-185]
#[test]
fn the_files_of_a_page_have_their_types_and_hidden_ones_are_not_sent() {
    let native = same::run(&page_package("page_files"), &["--target", "native"]);
    assert_eq!(native.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&native.stdout),
        "200 text/html; charset=utf-8 5 5 true\n\
         200 text/javascript; charset=utf-8 7 7 true\n\
         200 application/json 2 2 true\n\
         200 text/plain; charset=utf-8 200000 200000 true\n\
         404 application/problem+json 78 78 false\n\
         404 application/problem+json 78 78 false\n\
         404 application/problem+json 78 78 false\n\
         404 application/problem+json 78 78 false\n\
         404 application/problem+json 78 78 false\n\
         404 application/problem+json 78 78 false\n\
         404 application/problem+json 78 78 false\n\
         404 application/problem+json 78 78 false\n\
         404 application/problem+json 78 78 false\n\
         404 application/problem+json 78 78 false\n\
         404 application/problem+json 78 78 false\n\
         200 text/html; charset=utf-8 5 0 true\n\
         405 application/problem+json 93 93 false\n\
         304 - - 0 true\n\
         304 - - 0 true\n\
         200 text/html; charset=utf-8 5 5 true\n\
         page\n"
    );
}
