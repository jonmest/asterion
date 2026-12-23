//! The start program that a native program gets (decision 0029): the one without TLS and HTTP/2
//! unless the program sends requests or serves over TLS. A built program starts with a copy of its
//! start program.
//! Needs both start programs next to `asterion`: `just runtime`.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::files::folder;

use super::notes_page::copy;

/// The start program in the file `name` next to `asterion`.
fn start(name: &str) -> Vec<u8> {
    let asterion = Path::new(env!("CARGO_BIN_EXE_asterion"));
    fs::read(asterion.with_file_name(name)).unwrap()
}

/// The executable that `asterion build --target native` makes of the program in `place`.
fn built(place: &Path, name: &str) -> Vec<u8> {
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "native"])
        .arg(place)
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    fs::read(place.join("dist").join(name)).unwrap()
}

/// A program of one file, which has no name of its own.
fn program(folder_name: &str, source: &str) -> Vec<u8> {
    let place = folder::empty(folder_name);
    fs::write(place.join("src/main.ast"), source).unwrap();
    built(&place, "main")
}

// [PRG-16], [PRG-18]
#[test]
fn only_a_program_that_sends_requests_or_serves_over_tls_gets_the_start_program_with_tls() {
    let plain = start("asterion-start-plain");
    let full = start("asterion-start");
    assert!(plain.len() < full.len());
    let hello = program(
        "start_program_hello",
        "import std/core/console\n\nfn main() -> Unit does Console { Console.print_line(\"hello\") }\n",
    );
    assert!(hello.starts_with(&plain));
    let place = folder::empty("start_program_web_server");
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples");
    copy(&examples.join("web_server"), &place);
    assert!(built(&place, "web_server").starts_with(&plain));
    let client = "import std/core/console\nimport std/http with Http, HttpError\n\n\
                  fn main() -> Unit does Http, Console, Fail[HttpError] {\n  \
                  Console.print_line(http.text(http.get(\"https://example.com/\")?)?)\n}\n";
    assert!(program("start_program_client", client).starts_with(&full));
    let parts = "import std/http with Http, HttpError, HttpParts\n\n\
                 fn main() -> Unit does Http, HttpParts, Fail[HttpError] {\n  \
                 let _ = http.send_stream(http.request(Post, \"https://example.com/\"), \
                 fn(out) { http.write_text(out, \"a\")? })?\n}\n";
    assert!(program("start_program_parts", parts).starts_with(&full));
    let tls = "import std/async with Async\n\
               import std/http with HttpError, HttpServer, HttpSetup, TlsKeys\n\
               import std/http/route\n\n\
               fn main() -> Unit does HttpServer, HttpSetup, Async, Fail[HttpError] {\n  \
               let keys = TlsKeys { certificate: \"a.pem\", key: \"b.pem\" }\n  \
               http.serve_with(\"127.0.0.1:0\", http.settings().with_keys(keys), \
               [route.all(fn(request) http.response(200, request.url))])?\n}\n";
    assert!(program("start_program_tls_server", tls).starts_with(&full));
}
