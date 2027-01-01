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

/// What others see of the package that both the page and the service use.
const API: &str = "/// What the page can ask of the service.

pub import tasks (Tasks, checked)
pub import tasks_remote (answer, at)
";

/// The effect between the page and the service.
const TASKS: &str = r#"/// What the page can ask of the service.

import std/net/remote (Api, CallProblem)

pub(pkg) effect Tasks {
  /// The titles of all tasks, the first one first.
  fn all() -> Array[String] does Fail[CallProblem]

  /// Adds a task. Fails with the reason if the title is none.
  fn add(title: String) -> Result[Unit, String] does Fail[CallProblem]
}

/// Where the service answers. After a change of `Tasks`, `asterion api write` writes the functions
/// that send and answer its calls into `tasks_remote.ast` again.
pub(pkg) let api: Api = remote.api("/api/tasks", version: "1", reads: ["all"])

/// The title in `text`, without spaces around it. The service checks with it, and a page can too.
pub(pkg) fn checked(text: String) -> String does Fail[String] {
  let title = text.trim()
  if title.is_empty() { Fail.raise("Write what there is to do.") }
  title
}

test "a task needs a title" {
  assert(checked(" Buy tea ") == Ok("Buy tea"))
  assert(checked(" ") == Err("Write what there is to do."))
}
"#;

/// What `asterion api write` makes from it.
const TASKS_REMOTE: &str = r#"/// Made by `asterion api write` from `tasks.ast`. Change that file, and not this one.

import std/net/http (Http, Request, Response)
import std/net/remote

import tasks (Tasks)

/// `Tasks`, answered by the service at `address`, which has 30 seconds for each call.
pub(pkg) fn at[T, E](address: String, body: fn() -> T does (Tasks, E)) -> T does Http, E {
  let service = remote.service(tasks.api, address)
  handle body() {
    Tasks.all() => resume(service.call("all").send())
    Tasks.add(title) => resume(service.call("add").argument("title", title).send_result())
  }
}

/// The answer to a request that calls `Tasks`.
pub(pkg) fn answer(request: Request) -> Response does Tasks {
  with call = remote.answer(tasks.api, request)
  match call.operation() {
    "all" => call.reply(Tasks.all())
    "add" => call.reply_result(Tasks.add(call.argument("title")?))
    _ => call.unknown()
  }
}
"#;

/// What `asterion api check` compares with it.
const TASKS_LOCK: &str = r#"# Written by `asterion api write`. `asterion api check` compares the APIs with it.
api lib.Tasks at "/api/tasks" version "1"
  call add(title: String) -> Unit fails String
  read all() -> Array[String]
"#;

/// The page: the tasks of the service, and a form that adds one.
const PAGE: &str = r#"/// The page: the tasks of the service, and a form that adds one.

import PACKAGE_NAME_api (Tasks)
import std/net/remote
import std/web/page (
  PageRoute,
  View,
  field,
  form,
  h1,
  li,
  load,
  route,
  show,
  state,
  submit,
  text,
  ul,
)
import std/web/page/browser

fn tasks_page() -> Unit does View {
  let tasks = load {
    with PACKAGE_NAME_api.at(remote.here)
    Tasks.all()?
  }
  let title = state("")

  // If the service refuses the title, the form says why.
  let add = fn() {
    let written = title.get()
    with PACKAGE_NAME_api.at(remote.here)
    Tasks.add(written)??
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

import PACKAGE_NAME_api (Tasks)
import main
import std/async
import std/net/http
import std/web/page/visit

test "Enter adds a task, and a task without a title says why" {
  with async.simulated
  with tasks(["Buy tea"])
  with http.answered(PACKAGE_NAME_api.answer)
  let page = visit.open(main.app()).type_into("New task", "Drink it").press("Enter")
  assert(page.shows("Buy tea") && page.shows("Drink it"))
  assert(page.click("Add").shows("Write what there is to do."))
}

fn tasks[T, E](titles: Array[String], body: fn() -> T does (Tasks, E)) -> T does E {
  let mut titles = titles
  handle body() {
    Tasks.all() => resume(Ok(titles))
    Tasks.add(text) => {
      let checked = PACKAGE_NAME_api.checked(text)
      if let Ok(title) = checked { titles = titles.push(title) }
      resume(Ok(checked.map(fn(_) ())))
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

import PACKAGE_NAME_api (Tasks)
import std/net/http (path)
import std/net/http/static
import std/observe/log
import std/system/env (Env)

/// Runs `body` with the tasks in memory.
fn in_memory[T, E](body: fn() -> T does (Tasks, E)) -> T does E {
  let mut titles: Array[String] = []
  handle body() {
    Tasks.all() => resume(Ok(titles))
    Tasks.add(text) => {
      let checked = PACKAGE_NAME_api.checked(text)
      if let Ok(title) = checked { titles = titles.push(title) }
      resume(Ok(checked.map(fn(_) ())))
    }
  }
}

fn main() {
  with log.to_standard_error
  let folder = Env.variable("PACKAGE_UPPER_FILES")?
  with in_memory
  http.serve(Env.variable("PACKAGE_UPPER_ADDRESS")?, fn(request) match request.path()? {
    path"/api/tasks/${..}" => PACKAGE_NAME_api.answer(request)
    path"/${..rest}" => static.file(request, folder, rest.steps())?
  })?
}

test "a task that was added is in the list" {
  with in_memory
  assert(Tasks.add(" Buy tea ")?.is_ok() && Tasks.add("")?.is_err())
  assert(Tasks.all()? == ["Buy tea"])
}
"#;

/// The manifest of a package of the app that uses its API, which may do what is in `allows`.
fn manifest(package: &str, api: &str, allows: &str) -> String {
    format!(
        "{}\n[dependencies]\n{api} = {{ path = \"../{api}\"{allows} }}\n",
        package_table(package)
    )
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
    let files = [
        ("asterion.toml".to_owned(), fill(WORKSPACE)),
        (".gitignore".to_owned(), "dist/\n".to_owned()),
        (format!("{api}/asterion.toml"), package_table(&api)),
        (format!("{api}/src/lib.ast"), fill(API)),
        (format!("{api}/src/tasks.ast"), TASKS.to_owned()),
        (
            format!("{api}/src/tasks_remote.ast"),
            TASKS_REMOTE.to_owned(),
        ),
        (format!("{api}/api.lock"), TASKS_LOCK.to_owned()),
        (
            format!("{page}/asterion.toml"),
            manifest(&page, &api, ", allows = [\"Http\"]"),
        ),
        (format!("{page}/index.html"), fill(INDEX)),
        (format!("{page}/src/main.ast"), fill(PAGE)),
        (format!("{page}/src/main_test.ast"), fill(PAGE_TEST)),
        (format!("{page}/style.css"), STYLE.to_owned()),
        (
            format!("{service}/asterion.toml"),
            manifest(&service, &api, ""),
        ),
        (format!("{service}/src/main.ast"), fill(SERVICE)),
    ];
    let files = files.into_iter();
    files.map(|(path, text)| File { path, text }).collect()
}
