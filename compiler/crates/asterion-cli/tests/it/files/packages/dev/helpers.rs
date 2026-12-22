//! Starts `asterion dev`, and asks it for files and events.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// How long a test waits for something that a correct program does quickly. A busy machine can
/// be slow, so this is generous. Only a broken program runs into it.
pub(crate) const DEADLINE: Duration = Duration::from_secs(60);

/// A program for a page, which says `word`.
pub(crate) fn program(word: &str) -> String {
    format!(
        "import std/console with Console\n\n\
         fn main() -> Unit does Console {{ Console.print_line(\"{word}\") }}\n"
    )
}

/// The package `name`, with `program("first")`, and without `index.html`.
pub(crate) fn package(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dev")
        .join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(folder.join("src")).unwrap();
    let manifest = format!("[package]\nname = \"{name}\"\ntargets = [\"browser\"]\n");
    fs::write(folder.join("asterion.toml"), manifest).unwrap();
    fs::write(folder.join("src/main.ast"), program("first")).unwrap();
    folder
}

/// A port that was free a moment ago.
pub(crate) fn free_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.local_addr().unwrap().port()
}

/// A running `asterion dev`, which is ended when the test ends.
pub(crate) struct Dev {
    pub(crate) child: Child,
    pub(crate) port: u16,
    /// What it printed to the standard error so far.
    errors: Arc<Mutex<String>>,
}

impl Drop for Dev {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

impl Dev {
    /// What it printed to the standard error so far.
    pub(crate) fn printed(&self) -> String {
        self.errors.lock().unwrap().clone()
    }

    /// Whether it prints `text` to the standard error, which can come later than the address.
    pub(crate) fn prints(&self, text: &str) -> bool {
        let step = Duration::from_millis(10);
        let mut looks = 0..DEADLINE.as_millis() / step.as_millis();
        looks.any(|_| {
            thread::sleep(step);
            self.printed().contains(text)
        })
    }
}

/// Starts `asterion dev` for `folder` with the arguments `more`, and waits until it serves.
pub(crate) fn start(folder: &Path, more: &[&str]) -> Dev {
    let port = free_port();
    let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("dev")
        .arg(folder)
        .args(["--port", &port.to_string()])
        .args(more)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let errors = Arc::new(Mutex::new(String::new()));
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let printed = Arc::clone(&errors);
    thread::spawn(move || {
        let mut line = String::new();
        while stderr.read_line(&mut line).is_ok_and(|count| count > 0) {
            printed.lock().unwrap().push_str(&line);
            line.clear();
        }
    });
    let mut line = String::new();
    let stdout = child.stdout.take().unwrap();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    assert_eq!(line, format!("serving http://127.0.0.1:{port}/\n"));
    Dev {
        child,
        port,
        errors,
    }
}

/// An answer of the server.
pub(crate) struct Answer {
    /// The first line, as `HTTP/1.1 200 OK`.
    pub(crate) status: String,
    pub(crate) head: String,
    pub(crate) body: String,
}

/// Asks the server on `port` with `request`, which is whole.
pub(crate) fn ask(port: u16, request: &str) -> Answer {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(DEADLINE)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    Answer {
        status: head.lines().next().unwrap().to_owned(),
        head: head.to_owned(),
        body: body.to_owned(),
    }
}

/// Gets `path` from the server on `port`.
pub(crate) fn get(port: u16, path: &str) -> Answer {
    ask(port, &format!("GET {path} HTTP/1.1\r\nhost: here\r\n\r\n"))
}

/// The events that the server sends to a page.
pub(crate) struct Events {
    reader: BufReader<TcpStream>,
}

impl Events {
    /// Listens for events, as a page does. When this returns, the server knows the page.
    pub(crate) fn open(port: u16) -> Self {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(DEADLINE)).unwrap();
        let request = "GET /.asterion/events HTTP/1.1\r\nhost: here\r\n\r\n";
        stream.write_all(request.as_bytes()).unwrap();
        let mut events = Self {
            reader: BufReader::new(stream),
        };
        let head = events.block();
        assert!(head.contains("content-type: text/event-stream"), "{head}");
        assert_eq!(events.block(), "retry: 500\n");
        events
    }

    /// The lines up to the next empty one.
    fn block(&mut self) -> String {
        let mut block = String::new();
        loop {
            let mut line = String::new();
            self.reader.read_line(&mut line).unwrap();
            assert!(!line.is_empty(), "the server closed the events");
            if line.trim_end().is_empty() {
                return block;
            }
            block.push_str(&line.replace('\r', ""));
        }
    }

    /// The name and the data of the next event, after the comments that keep the connection.
    pub(crate) fn next(&mut self) -> (String, String) {
        loop {
            let block = self.block();
            let Some(rest) = block.strip_prefix("event: ") else {
                continue;
            };
            let (name, data) = rest.split_once('\n').unwrap();
            let data = data.lines().map(|line| line.strip_prefix("data:").unwrap());
            let data: Vec<_> = data
                .map(|line| line.strip_prefix(' ').unwrap_or(line))
                .collect();
            return (name.to_owned(), data.join("\n"));
        }
    }
}
