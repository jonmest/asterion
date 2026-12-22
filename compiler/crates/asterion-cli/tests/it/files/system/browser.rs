//! Running a built program the way a browser does.

use std::fs;
use std::process::Command;

use crate::files::folder;

/// JavaScript that prints `logs` and `errors` of a program that runs without
/// `process`. It prints them when `entries` lines have come in and a short time has passed, so
/// a program that is slow on a busy machine is still caught. A program that never prints that
/// many lines is printed after 15 seconds.
pub(super) fn capture(entries: usize) -> String {
    format!(
        "const finish = () => saved.stdout.write(logs.join('|') + '::' + errors.join('|'), \
         () => saved.exit());\n\
         const giveUp = setTimeout(finish, 15000);\n\
         const poll = setInterval(() => {{\n\
         if (logs.length + errors.length >= {entries}) {{\n\
         clearInterval(poll);\n\
         clearTimeout(giveUp);\n\
         setTimeout(finish, 100);\n\
         }}\n\
         }}, 5);"
    )
}

/// Builds `source` and runs it without `process`, with `page` as JavaScript before it, and gives
/// what it printed once `entries` lines have come in.
pub(super) fn run_in_page(name: &str, source: &str, page: &str, entries: usize) -> String {
    let place = folder::empty(name);
    fs::write(place.join("src/main.ast"), source).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", place.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let js = fs::read_to_string(place.join("dist/main.js")).unwrap();
    let wrapper = format!(
        "const logs = [];\nconst errors = [];\nconst saved = globalThis.process;\n\
         globalThis.process = undefined;\nconsole.log = (line) => logs.push(line);\n\
         console.error = (line) => errors.push(line);\n{page}\n{js}\n{}\n",
        capture(entries)
    );
    let file = place.join("dist/page.mjs");
    fs::write(&file, wrapper).unwrap();
    let ran = Command::new("node").arg(&file).output().unwrap();
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    String::from_utf8(ran.stdout).unwrap()
}

const SHOW: &str = r#"import std/console with Console
import std/http with Http

fn show(url: String) -> Unit does Console, Http {
  match try http.get(url) {
    Ok(response) => Console.print_line("${response.status} ${(try response.text()).unwrap_or("")}")
    Err(error) => Console.print_line(error.display())
  }
}
"#;

// [PRG-16]
#[test]
fn a_url_without_a_scheme_is_relative_to_the_page() {
    let source = format!(
        "{SHOW}\nfn main() -> Unit does Console, Http {{\n  show(\"/notes?q=a\")\n  \
         show(\"stats\")\n  show(\"https://other.test/x\")\n}}\n"
    );
    let page = "globalThis.location = { href: 'http://page.test/app/index.html' };\n\
                globalThis.fetch = async (url) => new Response(String(url));";
    let printed = run_in_page("system_http_page_relative", &source, page, 3);
    assert_eq!(
        printed,
        "200 http://page.test/notes?q=a|200 http://page.test/app/stats|200 https://other.test/x::"
    );
}

// [PRG-16]
#[test]
fn the_codes_of_the_platform_give_the_problems_of_the_language() {
    let source = format!(
        "{SHOW}\nfn main() -> Unit does Console, Http {{\n  show(\"http://a.test/refused\")\n  \
         show(\"http://a.test/name\")\n  show(\"http://a.test/time\")\n  \
         show(\"http://a.test/closed\")\n  show(\"http://a.test/browser\")\n}}\n"
    );
    let page = "const codes = { refused: 'ECONNREFUSED', name: 'ENOTFOUND', \
                time: 'UND_ERR_CONNECT_TIMEOUT', closed: 'UND_ERR_SOCKET' };\n\
                globalThis.fetch = async (url) => {\n\
                const code = codes[String(url).split('/').pop()];\n\
                if (code === undefined) throw new TypeError('Failed to fetch');\n\
                const cause = Object.assign(new Error(`system says ${code}`), { code });\n\
                throw new TypeError('fetch failed', { cause });\n};";
    let printed = run_in_page("system_http_page_codes", &source, page, 5);
    let lines: Vec<&str> = printed.trim_end_matches("::").split('|').collect();
    assert_eq!(
        lines,
        [
            "`http://a.test/refused`: the server refused the connection (system says ECONNREFUSED)",
            "`http://a.test/name`: the name of the server was not found (system says ENOTFOUND)",
            "`http://a.test/time`: the time to wait for an answer ran out (system says \
             UND_ERR_CONNECT_TIMEOUT)",
            "`http://a.test/closed`: the connection was closed before the answer was whole \
             (system says UND_ERR_SOCKET)",
            "`http://a.test/browser`: no answer came (Failed to fetch)",
        ]
    );
}
