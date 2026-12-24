//! The files of `asterion new --app <name>`: a workspace with an API, a page, and its service
//! (PKG-20, PKG-30).

use super::{File, package_table};

/// The workspace with the three packages, and the variables of the app.
const WORKSPACE: &str = r#"[workspace]
packages = ["PACKAGE_NAME_api", "PACKAGE_NAME_page", "PACKAGE_NAME_service"]

[app]
page = "PACKAGE_NAME_page"
service = "PACKAGE_NAME_service"
address = "PACKAGE_UPPER_ADDRESS"
files = "PACKAGE_UPPER_FILES"
assets = ["style.css"]
"#;

/// The package that both the page and the service use.
const API: &str = r#"/// What the page can ask of the service.

import std/net/remote with Api

pub effect Tasks {
  /// The titles of all tasks, the first one first.
  fn all() -> Array[String]
  /// Adds a task. Fails with the reason if the title is none.
  fn add(title: String) -> Unit does Fail[String]
} deriving (Remote(all))

/// Where the service answers calls of `Tasks`.
pub fn api() -> Api { Api { path: "/api/tasks", version: "1" } }

/// The title in `text`, without spaces around it. The service checks with it, and a page can too.
pub fn checked(text: String) -> String does Fail[String] {
  let title = text.trim()
  if title.is_empty() { Fail.raise("Write what there is to do.") }
  title
}

test "a task needs a title" {
  assert(checked(" Buy tea ") == Ok("Buy tea"))
  assert(checked(" ") == Err("Write what there is to do."))
}
"#;

/// The page: the tasks of the service, and a form that adds one.
const PAGE: &str = r#"/// The page: the tasks of the service, and a form that adds one.

import PACKAGE_NAME_api with Tasks
import std/web/page with
  PageRoute, View, ask, field, form, h1, li, load, route, show, state, submit, text, ul
import std/web/page/browser

fn tasks_page() -> Unit does View {
  let tasks = load(Tasks.exchange) { Tasks.all() }
  let title = state("")

  // If the service refuses the title, the form says why.
  let add = fn() {
    let written = title.get()
    ask(Tasks.exchange) { Tasks.add(written)? }?
    title.set("")
    tasks.reload()
  }

  h1 { text("Things to do") }
  form(add) {
    field("New task", title)
    submit("Add")
  }
  show(tasks, fn(titles) {
    ul {
      for title in titles { li { text(title) } }
    }
  })
}

/// The pages of the app, each with its address.
pub fn app() -> Array[PageRoute] { [route("/", tasks_page)] }

fn main() { browser.run(app()) }
"#;

/// The page test: the real page code against a service in the same process.
const PAGE_TEST: &str = r#"/// The page as a person uses it, with a service that is only a handler in this process.

import PACKAGE_NAME_api with Tasks
import main
import std/async
import std/net/http with Request, Response
import std/web/page/visit

  HttpServer.serve(Env.var("PACKAGE_UPPER_ADDRESS")?, [
    // The tasks are around the whole server, so the route only asks for them.
    Tasks.route(fn(call) call()),
    static.files("/", folder),
test "Enter adds a task, and a task without a title says why" {
  let mut titles = ["Buy tea"]
  with async.simulate

  handle Tasks.answered(fn(call) call(), fn() {
    let page = visit.open(main.app()).type_into("New task", "Drink it").press("Enter")
    assert(page.shows("Buy tea") && page.shows("Drink it"))
    assert(page.click("Add").shows("Write what there is to do."))
  }) {
    Tasks.all() => resume(titles)
    Tasks.add(text) => {
      let checked = PACKAGE_NAME_api.checked(text)
      if let Ok(title) = checked { titles = titles.push(title) }
      resume(checked.map(fn(_) ()))
    }
  }
}
"#;

/// The HTML of the page. Its script is the one that `asterion build` writes into `dist`.
const INDEX: &str = r#"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width" />
    <title>Things to do</title>
    <link rel="stylesheet" href="/style.css" />
  </head>
  <body>
    <main id="app"></main>
    <script type="module" src="/dist/main.js"></script>
  </body>
</html>
"#;

/// How the page looks, by the classes of `std/web/page`.
const STYLE: &str = r"body { max-width: 32rem; margin: 2rem auto; padding: 0 1rem; font: 1.05rem system-ui; }
input { display: block; width: 100%; box-sizing: border-box; font: inherit; padding: 0.4rem; }
button { font: inherit; margin: 0.5rem 0; padding: 0.25rem 1rem; }
.problem { color: #b00020; }
.waiting { color: #555; }
";

/// The service: answers `Tasks`, and sends the files of the page.
const SERVICE: &str = r#"/// The service: keeps the tasks while it runs, and sends the files of the page.

import PACKAGE_NAME_api with Tasks
import std/env with Env
import std/net/http with HttpServer
import std/net/http/static

/// Runs `body` with the tasks in memory.
fn in_memory[T, E](body: fn() -> T does (Tasks, E)) -> T does E {
  let mut titles: Array[String] = []
  handle body() {
    Tasks.all() => resume(titles)
    Tasks.add(text) => {
      let checked = PACKAGE_NAME_api.checked(text)
      if let Ok(title) = checked { titles = titles.push(title) }
      resume(checked.map(fn(_) ()))
    }
  }
}

fn main() {
  let folder = Env.var("PACKAGE_UPPER_FILES")?
  with in_memory
  HttpServer.serve(Env.var("PACKAGE_UPPER_ADDRESS")?, [
    // The tasks are around the whole server, so the route only asks for them.
    Tasks.route(fn(call) call()),
    static.files("/", folder),
  ])?
}

test "a task that was added is in the list" {
  let titles = in_memory {
    let _ = Tasks.add(" Buy tea ")
    let _ = Tasks.add("")
    Tasks.all()
  }
  assert(titles == ["Buy tea"])
}
"#;

/// The manifest of one package of the app.
fn manifest(package: &str, dependency: Option<&str>) -> String {
    let dependencies = match dependency {
        Some(name) => format!("\n[dependencies]\n{name} = {{ path = \"../{name}\" }}\n"),
        None => String::new(),
    };
    format!("{}{dependencies}", package_table(package))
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
            path: format!("{page}/style.css"),
            text: STYLE.to_owned(),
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
