//! `asterion dev` and `asterion build` for an app: a page and its service (PKG-30). The runtime
//! library of the native target has to be next to `asterion`: `just runtime`.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

use crate::files::packages::dev::helpers::{self, DEADLINE, Dev, Events};

const MANIFEST: &str = "[workspace]\npackages = [\"shared\", \"page\", \"service\"]\n\n\
                        [app]\npage = \"page\"\nservice = \"service\"\naddress = \"APP_ADDRESS\"\n\
                        files = \"APP_FILES\"\nassets = [\"style.css\"]\n";

const SERVICE: &str = r#"import shared
import std/async with Async
import std/clock with Duration
import std/system/env with Env, EnvError
import std/http with HttpError, HttpParts, HttpServer, Request, Response
import std/http/route

fn endless(count: i64) -> i64 { 1 + endless(count + 1) }

fn answer(files: String, request: Request) -> Response
  does Async, HttpParts, Fail[HttpError] {
  match http.path(request) {
    "/api/word" => http.response(200, "${shared.word()}, ${files}")
    "/about" => http.response(200, "<p>about</p></body>").with_header("content-type", "text/html")
    "/api/stream" => http.response_stream(200, [], fn(out) {
      out.write_text("one\n")?
      Async.sleep(Duration.seconds(600))
    })?
    // A request that runs out of stack ends the service.
    "/api/end" => http.response(200, "${endless(0)}")
    _ => http.response(404, "nothing here")
  }
}

fn main() -> Unit does Env, Async, HttpParts, HttpServer, Fail[EnvError], Fail[HttpError] {
  let files = Env.var("APP_FILES")?
  http.serve(Env.var("APP_ADDRESS")?, [route.all(fn(request) answer(files, request)?)])?
}
"#;

fn write(folder: &Path, file: &str, text: &str) {
    let path = folder.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The word that the page and the service share.
fn shared(word: &str) -> String {
    format!("pub fn word() -> String {{ \"{word}\" }}\n")
}

/// An app whose page and service use the package `shared`.
fn app(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("app")
        .join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    write(&folder, "asterion.toml", MANIFEST);
    write(
        &folder,
        "shared/asterion.toml",
        "[package]\nname = \"shared\"\n",
    );
    write(&folder, "shared/src/lib.ast", &shared("first"));
    for name in ["page", "service"] {
        let manifest = format!(
            "[package]\nname = \"{name}\"\n\n[dependencies]\nshared = {{ path = \"../shared\" }}\n"
        );
        write(&folder, &format!("{name}/asterion.toml"), &manifest);
    }
    let page = "import shared\n\nfn main() -> Unit does Console { print_line(shared.word()) }\n";
    write(&folder, "page/src/main.ast", page);
    write(&folder, "page/index.html", "<p>mine</p></body>\n");
    write(&folder, "page/style.css", "p {}\n");
    write(&folder, "service/src/main.ast", SERVICE);
    folder
}

const STEP: Duration = Duration::from_millis(10);

/// How many steps `DEADLINE` has.
fn steps() -> u128 {
    DEADLINE.as_millis() / STEP.as_millis()
}

/// The port of the service that `dev` started last. The line can come a moment after the page.
fn service_port(dev: &Dev) -> u16 {
    let mut ports = (0..steps()).filter_map(|_| {
        let printed = dev.printed();
        let (_, after) = printed
            .rsplit_once("the service listens at 127.0.0.1:")
            .or_else(|| {
                sleep(STEP);
                None
            })?;
        after.lines().next().map(|port| port.parse().unwrap())
    });
    ports.next().unwrap()
}

/// Waits until nothing listens on `port`.
fn closed(port: u16) -> bool {
    (0..steps()).any(|_| {
        sleep(STEP);
        TcpStream::connect(("127.0.0.1", port)).is_err()
    })
}

// [PKG-30]
#[test]
fn a_page_and_its_service_are_served_at_one_address() {
    let folder = app("served");
    let dev = helpers::start(&folder, &[]);
    let index = helpers::get(dev.port, "/");
    assert!(
        index.body.starts_with("<p>mine</p><script"),
        "{}",
        index.body
    );
    let script = helpers::get(dev.port, "/dist/main.js");
    assert!(script.body.contains("\"first\""), "{}", script.body);
    assert_eq!(helpers::get(dev.port, "/style.css").body, "p {}\n");
    let page = fs::canonicalize(folder.join("page")).unwrap();
    let word = helpers::get(dev.port, "/api/word").body;
    assert_eq!(word, format!("first, {}", page.display()));
    // The sources are no files of the page, so the service answers.
    assert_eq!(helpers::get(dev.port, "/src/main.ast").body, "nothing here");
    // A page of the service shows the messages of the builds too.
    let about = helpers::get(dev.port, "/about");
    assert!(about.body.contains("EventSource"), "{}", about.body);
    assert!(
        about
            .head
            .contains(&format!("content-length: {}", about.body.len())),
        "{}",
        about.head
    );
    // What comes on a stream arrives while it is open.
    let mut stream = TcpStream::connect(("127.0.0.1", dev.port)).unwrap();
    stream.set_read_timeout(Some(DEADLINE)).unwrap();
    stream
        .write_all(b"GET /api/stream HTTP/1.1\r\nhost: here\r\n\r\n")
        .unwrap();
    let mut came = String::new();
    while !came.contains("one\n") {
        let mut buffer = [0; 1024];
        let count = stream.read(&mut buffer).unwrap();
        assert!(count > 0, "the stream ended: {came}");
        came.push_str(&String::from_utf8_lossy(&buffer[..count]));
    }
}

// [PKG-30]
#[test]
fn only_what_a_change_touches_is_built_again() {
    let folder = app("changing");
    let dev = helpers::start(&folder, &[]);
    let first = service_port(&dev);
    let mut events = Events::open(dev.port);

    // The page alone: the service goes on.
    write(&folder, "page/style.css", "p { color: red; }\n");
    assert_eq!(events.next().0, "reload");
    assert_eq!(service_port(&dev), first);
    let written = |file: &str| fs::metadata(folder.join(file)).unwrap().modified().unwrap();
    let page = written("page/dist/main.js");

    // The service alone, broken and mended. The one that runs goes on until the mended one starts.
    write(&folder, "service/src/main.ast", "fn main( {\n");
    let (event, messages) = events.next();
    assert!(
        event == "errors" && messages.contains("service/src/main.ast"),
        "{messages}"
    );
    assert!(
        helpers::get(dev.port, "/api/word")
            .body
            .starts_with("first, ")
    );
    write(
        &folder,
        "service/src/main.ast",
        &SERVICE.replace("nothing", "nobody"),
    );
    assert_eq!(events.next().0, "reload");
    assert_eq!(helpers::get(dev.port, "/none").body, "nobody here");
    assert!(closed(first));
    assert_eq!(written("page/dist/main.js"), page);

    // What both use.
    write(&folder, "shared/src/lib.ast", &shared("second"));
    assert_eq!(events.next().0, "reload");
    assert!(
        helpers::get(dev.port, "/api/word")
            .body
            .starts_with("second, ")
    );
    let script = helpers::get(dev.port, "/dist/main.js").body;
    assert!(script.contains("\"second\""), "{script}");
}

// [PKG-30]
#[test]
fn a_service_that_ends_is_said_and_starts_again_after_a_change() {
    let folder = app("ending_service");
    let dev = helpers::start(&folder, &[]);
    let mut events = Events::open(dev.port);
    helpers::get(dev.port, "/api/end");
    let (event, messages) = events.next();
    assert!(
        event == "errors" && messages.contains("the service ended"),
        "{messages}"
    );
    let answer = helpers::get(dev.port, "/api/word");
    assert_eq!(answer.status, "HTTP/1.1 502 Bad Gateway");
    write(
        &folder,
        "service/src/main.ast",
        &format!("{SERVICE}\n// Again.\n"),
    );
    assert_eq!(events.next().0, "reload");
    assert!(
        helpers::get(dev.port, "/api/word")
            .body
            .starts_with("first, ")
    );
}

// [PKG-30]
#[test]
fn the_service_ends_with_asterion_dev_however_it_ends() {
    let folder = app("ending");
    for signal in ["INT", "TERM", "KILL"] {
        let mut dev = helpers::start(&folder, &[]);
        let port = service_port(&dev);
        assert!(TcpStream::connect(("127.0.0.1", port)).is_ok());
        let sent = Command::new("kill")
            .args(["-s", signal, &dev.child.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
        dev.child.wait().unwrap();
        assert!(closed(port), "the service still runs after {signal}");
    }
}

// [PKG-30], [CMD-08]
#[test]
fn a_service_goes_on_if_it_is_the_same_program_and_ends_before_asterion_dev() {
    let folder = app("same");
    let mut dev = helpers::start(&folder, &[]);
    let port = service_port(&dev);
    let mut events = Events::open(dev.port);
    let commented = format!("{SERVICE}// A comment at the end.\n");
    write(&folder, "service/src/main.ast", &commented);
    assert_eq!(events.next().0, "reload");
    assert!(dev.prints("the service is the same program, which goes on"));
    assert!(dev.prints("service/src/main.ast\n"), "{}", dev.printed());
    assert_eq!(service_port(&dev), port);
    let id = dev.child.id().to_string();
    let sent = Command::new("kill").args(["-s", "INT", &id]).status();
    assert!(sent.unwrap().success());
    dev.child.wait().unwrap();
    // Nothing has to be waited for any more.
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
}

/// What `asterion` with `arguments` writes on the standard error, and whether it went well.
/// `ASTERION_RUNTIME` is `runtime`, if one is given.
fn asterion(arguments: &[&str], runtime: Option<&str>) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    command.args(arguments);
    if let Some(runtime) = runtime {
        command.env("ASTERION_RUNTIME", runtime);
    }
    let output = command.output().unwrap();
    (
        output.status.success(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

// [PKG-30]
#[test]
fn a_build_is_one_folder_with_the_service_and_the_page() {
    let folder = app("built");
    let path = folder.to_str().unwrap();
    let (is_good, native) = asterion(&["build", path], None);
    assert!(is_good, "{native}");
    assert!(
        native.contains("with APP_ADDRESS=127.0.0.1:8080 APP_FILES=page ./service\n"),
        "{native}"
    );
    let dist = folder.join("dist");
    assert!(
        fs::read(dist.join("service"))
            .unwrap()
            .starts_with(b"\x7fELF")
    );
    for file in ["index.html", "style.css", "dist/main.js"] {
        assert!(dist.join("page").join(file).is_file(), "{file}");
    }
    assert!(!dist.join("page/src").exists() && !dist.join("page/asterion.toml").exists());

    // The service is always a native program.
    let (is_good, missing) = asterion(&["build", path], Some("/nowhere"));
    assert!(!is_good && missing.contains("`just runtime`"), "{missing}");
    let (is_good, script) = asterion(&["build", "--target", "browser", path], None);
    assert!(
        !is_good && script.contains("the service of an app is a native program"),
        "{script}"
    );
}

// [PKG-30], [PKG-04]
#[test]
fn an_app_that_is_not_whole_is_refused() {
    let folder = app("refused");
    let path = folder.to_str().unwrap();
    let refused = |from: &str, to: &str| {
        write(&folder, "asterion.toml", &MANIFEST.replace(from, to));
        let (is_good, message) = asterion(&["build", path], None);
        assert!(!is_good);
        message
    };
    let unknown = refused("page = \"page\"", "page = \"site\"");
    assert!(
        unknown.contains("the page `site` is not in `packages`"),
        "{unknown}"
    );
    let missing = refused("address = \"APP_ADDRESS\"\n", "");
    assert!(missing.contains("`[app]` needs `address`"), "{missing}");
    let asset = refused("style.css", "../secret");
    assert!(asset.contains("has no `../secret`"), "{asset}");
    let same = refused("service = \"service\"", "service = \"page\"");
    assert!(same.contains("is both the page and the service"), "{same}");
    let key = refused("files =", "folder =");
    assert!(key.contains("`folder` is not a key of `[app]`"), "{key}");
    write(&folder, "asterion.toml", MANIFEST);
    let (is_good, api) = asterion(&["dev", path, "--api", "http://127.0.0.1:1"], None);
    assert!(!is_good && api.contains("a service of its own"), "{api}");
    fs::remove_file(folder.join("page/index.html")).unwrap();
    let (is_good, index) = asterion(&["dev", path], None);
    assert!(
        !is_good && index.contains("needs a file `index.html`"),
        "{index}"
    );
    assert!(index.contains("src=\"/dist/main.js\"></script>"), "{index}");
}

// [PKG-20], [PKG-30]
#[test]
fn a_new_app_builds_serves_and_its_tests_pass() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("app")
        .join("new_app");
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(&folder).unwrap();
    let made = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["new", "hello", "--app"])
        .current_dir(&folder)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let app = folder.join("hello");
    let path = app.to_str().unwrap();
    let tested = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["test", path])
        .output()
        .unwrap();
    assert!(
        tested.status.success(),
        "{}{}",
        String::from_utf8_lossy(&tested.stdout),
        String::from_utf8_lossy(&tested.stderr)
    );
    let printed = String::from_utf8_lossy(&tested.stdout);
    assert_eq!(
        printed.matches("1 of 1 tests passed").count(),
        3,
        "{printed}"
    );
    let dev = helpers::start(&app, &[]);
    let index = helpers::get(dev.port, "/");
    assert!(index.status.contains("200"));
    assert!(
        index.body.contains("<title>Things to do</title>"),
        "{}",
        index.body
    );
    assert!(index.body.contains("/dist/main.js"), "{}", index.body);
    let tasks = helpers::get(dev.port, "/api/tasks/all");
    assert!(tasks.status.contains("200"));
    assert_eq!(tasks.body, "[]");
    drop(dev);
    let (is_built, built) = asterion(&["build", path], None);
    assert!(is_built, "{built}");
    for file in [
        "page/index.html",
        "page/style.css",
        "page/dist/main.js",
        "hello_service",
    ] {
        assert!(app.join("dist").join(file).is_file(), "{file}");
    }
}
