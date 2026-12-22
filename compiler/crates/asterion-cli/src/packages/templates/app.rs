//! The files of `asterion new --app <name>`: a workspace with an API, a page, and its service
//! (PKG-20, PKG-30).

use super::{File, PAGE_JS};

/// The workspace with the three packages, and the variables of the app.
const WORKSPACE: &str = r#"[workspace]
packages = ["PACKAGE_NAME_api", "PACKAGE_NAME_page", "PACKAGE_NAME_service"]

[app]
page = "PACKAGE_NAME_page"
service = "PACKAGE_NAME_service"
address = "PACKAGE_UPPER_ADDRESS"
files = "PACKAGE_UPPER_FILES"
"#;

/// The package that both the page and the service use.
const API: &str = r#"//! What the page can ask of the service.

import std/remote with Api

/// What the page can ask the service.
pub effect Greeting {
  /// The greeting of the service.
  fn greet() -> String
} deriving (Remote(greet))

/// Where the service answers calls of `Greeting`.
pub fn api() -> Api { Api { path: "/api/greeting", version: "1" } }

test "the API says where the service answers" {
  assert(api().path == "/api/greeting")
  assert(api().version == "1")
}
"#;

/// The page: one typed call to the service, and a button that asks again.
const PAGE: &str = r#"//! The page: asks the service for its greeting and shows it.

import PACKAGE_NAME_api with Greeting
import std/async with Async
import std/foreign with IO
import std/http with Http

extern "js" from "./page.js" {
  /// Puts `text` on the page, in place of the text that was there.
  fn show(text: String) -> Unit does IO
  /// Waits until someone clicks the button of the page.
  fn next_click() -> Unit does IO, Async
}

/// The greeting that the service gives, or why the page could not get it.
pub fn greeting() -> String does Http, Async {
  match (try Greeting.at("") { Greeting.greet() }) {
    Ok(text) => text
    Err(problem) => "The service could not answer: ${problem}"
  }
}

fn main() -> Unit does IO, Http, Async {
  show(greeting())
  while true {
    next_click()
    show(greeting())
  }
}
"#;

/// The page test: the real page code against a service in the same process.
const PAGE_TEST: &str = r#"//! The page asks the service for its greeting, without a browser or a network.

import PACKAGE_NAME_api with Greeting
import main
import std/async
import std/http with Request, Response
import std/remote

fn answer(request: Request) -> Response does Greeting {
  remote.answer(PACKAGE_NAME_api.api(), request, Greeting.serve).unwrap_or(http.response(404, ""))
}

test "the page shows the greeting of the service" {
  let shown = async.simulate(fn() {
    handle remote.service(answer, fn() main.greeting()) {
      Greeting.greet() => resume("Hello from the service!")
    }
  })
  assert(shown == "Hello from the service!")
}
"#;

/// The HTML of the page. Its script is the one that `asterion build` writes into `dist`.
const INDEX: &str = r#"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width" />
    <title>PACKAGE_NAME_page</title>
  </head>
  <body>
    <script type="module" src="/dist/main.js"></script>
  </body>
</html>
"#;

/// The service: answers `Greeting`, and sends the files of the page.
const SERVICE: &str = r#"//! The service: answers `Greeting` and sends the files of the page.

import PACKAGE_NAME_api with Greeting
import std/async with Async
import std/env with Env, EnvError
import std/files with Files
import std/http with HttpError, HttpParts, HttpServer, Request, Response
import std/remote

/// Runs `body` with the greeting in memory.
fn in_memory[T, E](body: fn() -> T does (Greeting, E)) -> T does E {
  handle body() {
    Greeting.greet() => resume("Hello from the service!")
  }
}

fn answer(
  folder: String,
  request: Request,
) -> Response does Greeting, Files, HttpParts, Fail[HttpError] {
  match remote.answer(PACKAGE_NAME_api.api(), request, Greeting.serve) {
    Some(response) => response
    None => files.page(folder, request)
  }
}

fn main() -> Unit does Env, Files, HttpServer, HttpParts, Async, Fail[EnvError], Fail[HttpError] {
  let folder = Env.var("PACKAGE_UPPER_FILES")
  with in_memory
  http.serve(Env.var("PACKAGE_UPPER_ADDRESS"), fn(request) answer(folder, request))
}

test "the service answers the call of the page" {
  let text = in_memory { Greeting.greet() }
  assert(text == "Hello from the service!")
}
"#;

/// The manifest of one package of the app.
fn manifest(package: &str, dependency: Option<&str>) -> String {
    let dependencies = match dependency {
        Some(name) => format!("\n[dependencies]\n{name} = {{ path = \"../{name}\" }}\n"),
        None => String::new(),
    };
    format!("[package]\nname = \"{package}\"\nversion = \"0.1.0\"\n{dependencies}")
}

/// The files of the app `name`, in the order in which they are written.
pub(super) fn files(name: &str) -> Vec<File> {
    let upper = name.to_ascii_uppercase();
    let fill = |template: &str| {
        template
            .replace("PACKAGE_UPPER", &upper)
            .replace("PACKAGE_NAME", name)
    };
    let api = format!("{name}_api");
    let page = format!("{name}_page");
    let service = format!("{name}_service");
    vec![
        File {
            path: "asterion.toml".to_owned(),
            text: fill(WORKSPACE),
        },
        File {
            path: ".gitignore".to_owned(),
            text: "dist/\n".to_owned(),
        },
        File {
            path: format!("{api}/asterion.toml"),
            text: manifest(&api, None),
        },
        File {
            path: format!("{api}/src/lib.ast"),
            text: fill(API),
        },
        File {
            path: format!("{page}/asterion.toml"),
            text: manifest(&page, Some(&api)),
        },
        File {
            path: format!("{page}/index.html"),
            text: fill(INDEX),
        },
        File {
            path: format!("{page}/src/main.ast"),
            text: fill(PAGE),
        },
        File {
            path: format!("{page}/src/main_test.ast"),
            text: fill(PAGE_TEST),
        },
        File {
            path: format!("{page}/src/page.js"),
            text: PAGE_JS.to_owned(),
        },
        File {
            path: format!("{service}/asterion.toml"),
            text: manifest(&service, Some(&api)),
        },
        File {
            path: format!("{service}/src/main.ast"),
            text: fill(SERVICE),
        },
    ]
}
