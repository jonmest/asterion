//! `asterion lsp`, driven over its pipes as an editor drives it.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use crate::files::folder;

const PRICES: &str = "/// The price of `count` items, in cents.
pub fn price(count: i32) -> i32 { count * 250 }
";

const MAIN: &str = "import std/console with Console
import prices with price

fn main() -> Unit does Console {
  let total = price(3)
  Console.print_line(\"${total}\")
}
";

/// The server, which is ended when the test ends, also when it fails.
pub(crate) struct Server {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            self.child.kill().ok();
            self.child.wait().ok();
        }
    }
}

impl Server {
    /// Starts it with the folder that the tests share for copies of the standard library, which is
    /// never that of the user.
    pub(crate) fn start() -> Self {
        Self::start_with(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("lsp_cache"))
    }

    pub(crate) fn start_with(cache: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .arg("lsp")
            .env("ASTERION_CACHE", cache)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            input,
            output,
        }
    }

    pub(crate) fn send(&mut self, body: &str) {
        let message = format!("Content-Length: {}\r\n\r\n{body}", body.len());
        self.input.write_all(message.as_bytes()).unwrap();
        self.input.flush().unwrap();
    }

    /// The next message. Only messages of the protocol come on the standard output.
    fn receive(&mut self) -> String {
        let mut length = None;
        loop {
            let mut line = String::new();
            assert!(
                self.output.read_line(&mut line).unwrap() > 0,
                "the server ended"
            );
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            let (name, value) = line.split_once(": ").unwrap();
            assert_eq!(name, "Content-Length", "{line}");
            length = Some(value.parse::<usize>().unwrap());
        }
        let mut body = vec![0; length.unwrap()];
        self.output.read_exact(&mut body).unwrap();
        String::from_utf8(body).unwrap()
    }

    /// The next message that contains `part`. The server sends others meanwhile, such as
    /// diagnostics.
    pub(crate) fn receive_with(&mut self, part: &str) -> String {
        loop {
            let message = self.receive();
            if message.contains(part) {
                return message;
            }
        }
    }
}

/// Text as a string of JSON.
fn quoted(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n");
    format!("\"{escaped}\"")
}

fn uri(path: &Path) -> String {
    let path = fs::canonicalize(path).unwrap();
    format!("file://{}", path.display()).replace(' ', "%20")
}

/// The message that an editor opened `file` with `text`.
pub(crate) fn opened(file: &Path, text: &str) -> String {
    opened_at(&uri(file), text)
}

fn opened_at(uri: &str, text: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"asterion","version":1,"text":{}}}}}}}"#,
        quoted(text)
    )
}

fn at(id: u32, method: &str, uri: &str, line: u32, character: u32) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":{line},"character":{character}}}}}}}"#
    )
}

fn change(uri: &str, version: u32, text: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{uri}","version":{version}}},"contentChanges":[{{"text":{}}}]}}}}"#,
        quoted(text)
    )
}

/// A package with two files, and the addresses of `main.ast` and `prices.ast`.
fn package() -> (String, String) {
    let folder = folder::empty("lsp_session");
    fs::write(folder.join("asterion.toml"), "[package]\nname = \"shop\"\n").unwrap();
    fs::write(folder.join("src/prices.ast"), PRICES).unwrap();
    fs::write(folder.join("src/main.ast"), MAIN).unwrap();
    let main = uri(&folder.join("src/main.ast"));
    (main, uri(&folder.join("src/prices.ast")))
}

/// Opens `main.ast` with an error that the file on the disk does not have, and fixes it.
fn diagnostics(server: &mut Server, main: &str) {
    let wrong = MAIN.replace("price(3)", "price(\"3\")");
    server.send(&opened_at(main, &wrong));
    let found = server.receive_with("publishDiagnostics");
    assert!(found.contains(r#""code":"TYP-15""#), "{found}");
    assert!(
        found.contains(r#""start":{"character":20,"line":4}"#),
        "{found}"
    );
    server.send(&change(main, 2, MAIN));
    let cleared = server.receive_with("publishDiagnostics");
    assert!(cleared.contains(r#""diagnostics":[]"#), "{cleared}");
}

/// Asks about `price` in `main.ast`, and formats it.
fn questions(server: &mut Server, main: &str, prices: &str) {
    server.send(&at(2, "textDocument/hover", main, 4, 15));
    let hover = server.receive_with(r#""id":2"#);
    assert!(hover.contains("fn price(count: i32) -> i32"), "{hover}");
    assert!(
        hover.contains("The price of `count` items, in cents."),
        "{hover}"
    );
    server.send(&at(3, "textDocument/definition", main, 4, 15));
    let definition = server.receive_with(r#""id":3"#);
    assert!(
        definition.contains(&format!(r#""uri":"{prices}""#)),
        "{definition}"
    );
    assert!(
        definition.contains(r#""start":{"character":7,"line":1}"#),
        "{definition}"
    );
    server.send(&change(main, 3, &MAIN.replace("let total", "let   total")));
    let formatting = format!(
        r#"{{"jsonrpc":"2.0","id":4,"method":"textDocument/formatting","params":{{"textDocument":{{"uri":"{main}"}},"options":{{"tabSize":2,"insertSpaces":true}}}}}}"#
    );
    server.send(&formatting);
    let formatted = server.receive_with(r#""id":4"#);
    // The standard library is a group of its own among the imports.
    let tidy = MAIN.replace("\nimport prices", "\n\nimport prices");
    assert!(
        formatted.contains(&format!(r#""newText":{}"#, quoted(&tidy))),
        "{formatted}"
    );
}

// [PKG-24]
#[test]
fn an_editor_gets_diagnostics_types_declarations_and_formatting() {
    let (main, prices) = package();
    let mut server = Server::start();
    server.send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#);
    let initialized = server.receive_with(r#""id":1"#);
    assert!(
        initialized.contains(r#""positionEncoding":"utf-16""#),
        "{initialized}"
    );
    server.send(r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#);
    diagnostics(&mut server, &main);
    questions(&mut server, &main, &prices);
    server.send(r#"{"jsonrpc":"2.0","id":5,"method":"shutdown"}"#);
    let shut = server.receive_with(r#""id":5"#);
    assert!(shut.contains(r#""result":null"#), "{shut}");
    server.send(r#"{"jsonrpc":"2.0","method":"exit"}"#);
    let status = server.child.wait().unwrap();
    assert!(status.success());
    let mut errors = String::new();
    let mut stderr = server.child.stderr.take().unwrap();
    stderr.read_to_string(&mut errors).unwrap();
    assert_eq!(errors, "");
}
