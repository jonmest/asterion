//! The example `projects_board`: its build serves the page and the API over TLS, and its page works
//! in Chrome while `asterion dev` runs (PKG-30).

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use crate::files::folder;
use crate::files::packages::dev::helpers;
use crate::files::system::web_server::notes_page;

/// A process that is ended when the test ends.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// A copy of the example, with the library `ui` that it uses.
fn board(name: &str) -> PathBuf {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples");
    let place = folder::empty(name);
    for example in ["projects_board", "ui"] {
        notes_page::copy(&examples.join(example), &place.join(example));
    }
    place.join("projects_board")
}

/// Reads what `child` prints up to a line that starts with `start`, and gives the rest of that line.
fn line(child: &mut Child, start: &str) -> String {
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut found = lines.filter_map(|line| line.unwrap().strip_prefix(start).map(str::to_owned));
    found.next().unwrap()
}

/// What the script `code` prints, which Node runs with `variables`.
fn node(arguments: &[&str], variables: &[(&str, &str)]) -> String {
    let ran = Command::new("node")
        .args(arguments)
        .envs(variables.iter().copied())
        .output()
        .unwrap();
    let printed = String::from_utf8(ran.stdout).unwrap();
    let errors = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{printed}{errors}");
    printed
}

/// Asks the built service for its page, and signs up, adds a project, and lists it.
const CLIENT: &str = r#"
const base = process.env.BASE;
const page = await fetch(`${base}/`);
console.log(page.status, page.headers.get("content-type"), (await page.text()).includes('id="app"'));
console.log((await fetch(`${base}/dist/main.js`)).status, (await fetch(`${base}/board.json`)).status);
const call = (name, body, cookie = "") =>
  fetch(`${base}/api/board/${name}`, { method: "POST", body: JSON.stringify(body), headers: { cookie } });
console.log((await call("add", { title: "Tea" })).status);
const made = await call("sign_up", { name: "Ada", password: "correct horse" });
const [cookie, ...rules] = made.headers.get("set-cookie").split("; ");
console.log(made.status, rules.join(" "));
console.log((await call("add", { title: "" }, cookie)).status);
console.log(await (await call("add", { title: "Tea" }, cookie)).text());
"#;

// [PKG-30], [PRG-18], [PRG-30]
#[test]
fn the_build_of_the_board_serves_its_page_and_its_api_over_tls() {
    let folder = board("board_built");
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("build")
        .arg(&folder)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{errors}");
    let certificates =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/conformance/certificates");
    let data = folder.join("data.json");
    let mut service = Running(
        Command::new(folder.join("dist/board_service"))
            .current_dir(folder.join("dist"))
            .env(
                "BOARD_ADDRESS",
                format!("127.0.0.1:{}", helpers::free_port()),
            )
            .env("BOARD_FILES", "page")
            .env("BOARD_DATA", &data)
            .env("BOARD_CERTIFICATE", certificates.join("localhost.pem"))
            .env("BOARD_KEY", certificates.join("key.pem"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let base = line(&mut service.0, "the board is at ");
    let base = base.replace("127.0.0.1", "localhost");
    let printed = node(
        &["--input-type=module", "-e", CLIENT],
        &[
            ("BASE", &base),
            // The certificates are for tests only, and nothing leaves the machine.
            ("NODE_TLS_REJECT_UNAUTHORIZED", "0"),
        ],
    );
    assert_eq!(
        printed,
        "200 text/html; charset=utf-8 true\n\
         200 404\n\
         403\n\
         200 HttpOnly SameSite=Strict Path=/ Max-Age=2592000 Secure\n\
         400\n\
         {\"id\":1,\"title\":\"Tea\",\"owner\":\"Ada\",\"stage\":{\"type\":\"Planned\"}}\n"
    );
    let kept = fs::read_to_string(data).unwrap();
    assert!(kept.contains("\"title\":\"Tea\"") && !kept.contains("correct horse"));
}

// [PKG-30], [PRG-24]
#[test]
fn a_person_signs_in_and_sees_a_live_change_in_a_browser() {
    let Some(chrome) = notes_page::chrome() else {
        return;
    };
    let folder = board("board_dev");
    let profile = folder.join("chrome");
    fs::create_dir_all(&profile).unwrap();
    let mut dev = Running(
        Command::new(env!("CARGO_BIN_EXE_asterion"))
            .arg("dev")
            .arg(&folder)
            .args(["--port", &helpers::free_port().to_string()])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let base = line(&mut dev.0, "serving ");
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/packages/dev/board.mjs");
    let printed = node(
        &[script.to_str().unwrap()],
        &[
            ("BASE", base.trim_end_matches('/')),
            ("CHROME", chrome.to_str().unwrap()),
            ("PROFILE", profile.to_str().unwrap()),
        ],
    );
    assert!(printed.ends_with("all steps passed\n"), "{printed}");
}
