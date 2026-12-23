//! Runs a program on both targets, each in a folder of its own, and compares what they print. A
//! client that both have talks to a server that is a native program of its own.

use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

/// Writes a package with `source` as its `main.ast` into a new folder, with a folder `work` to run
/// it in.
pub(crate) fn package(name: &str, source: &str) -> PathBuf {
    let place = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if place.exists() {
        fs::remove_dir_all(&place).unwrap();
    }
    fs::create_dir_all(place.join("src")).unwrap();
    fs::create_dir_all(place.join("work")).unwrap();
    fs::write(
        place.join("asterion.toml"),
        format!("[package]\nname = \"{name}\"\n"),
    )
    .unwrap();
    fs::write(place.join("src/main.ast"), source).unwrap();
    place
}

/// How closely the runtime library checks the objects: as `ASTERION_CHECK_OBJECTS` says, or at the
/// end at least.
fn check_objects() -> String {
    env::var("ASTERION_CHECK_OBJECTS").unwrap_or_else(|_| "1".to_owned())
}

/// Runs the package with `asterion run`, and the arguments after `target`, in its folder `work`.
pub(crate) fn run(place: &Path, target: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
        .args(target)
        .arg(place)
        .current_dir(place.join("work"))
        .env("ASTERION_CHECK_OBJECTS", check_objects())
        .output()
        .unwrap()
}

/// Runs `source` on JavaScript and on the native target, and checks that both print the same and
/// end the same. Gives back what they printed.
pub(crate) fn same_on_both(name: &str, source: &str) -> String {
    let javascript = run(
        &package(&format!("{name}_javascript"), source),
        &["--target", "browser"],
    );
    let native = run(&package(&format!("{name}_native"), source), &[]);
    let printed = |output: &Output| String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        javascript.status.success(),
        "{}",
        String::from_utf8_lossy(&javascript.stderr)
    );
    assert_eq!(
        (printed(&native), native.status.code()),
        (printed(&javascript), javascript.status.code()),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    printed(&native)
}

/// What a program prints that runs on the native target only.
pub(crate) fn printed_natively(name: &str, source: &str) -> String {
    let ran = run(&package(name, source), &[]);
    let errors = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{errors}");
    String::from_utf8(ran.stdout).unwrap()
}

/// A server that runs until the test ends.
pub(crate) struct Serving {
    child: Child,
    /// The addresses that it printed, one on each line.
    pub(crate) addresses: Vec<String>,
}

impl Drop for Serving {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

/// Starts the native program `source`, which prints `count` addresses that it listens at.
pub(crate) fn serving(name: &str, source: &str, count: usize) -> Serving {
    let place = package(&format!("{name}_server"), source);
    let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
        .arg(&place)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let addresses: Vec<String> = lines.take(count).map(Result::unwrap).collect();
    let serving = Serving { child, addresses };
    assert_eq!(serving.addresses.len(), count, "{name} did not start");
    serving
}

/// The end of a server of the tests: it gives each connection to `answer` in a task of its own.
const ANSWER_ALL: &str = r#"
fn main() -> Unit does Net, Async, Console, Fail[NetError] {
  let listener = Net.listen("127.0.0.1:0")?
  print_line(net.address(listener))
  async.scope(fn(scope) {
    while true {
      let connection = Net.accept(listener)?
      async.start(scope, fn() answer(connection))
    }
  })?
}
"#;

/// What `run` says that `client` prints. `ADDRESS` in it is the address of `server`, a native program
/// without `main` whose function `answer` answers a connection.
fn asking(name: &str, server: &str, client: &str, run: fn(&str, &str) -> String) -> String {
    let serving = serving(name, &format!("{server}{ANSWER_ALL}"), 1);
    let address = serving.addresses.first().unwrap();
    run(name, &client.replace("ADDRESS", address))
}

/// What `client` prints on both targets, which has to be the same.
pub(crate) fn same_client(name: &str, server: &str, client: &str) -> String {
    asking(name, server, client, same_on_both)
}

/// What `client` prints on the native target.
pub(crate) fn native_client(name: &str, server: &str, client: &str) -> String {
    asking(name, server, client, printed_natively)
}
