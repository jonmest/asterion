//! A server that speaks as much of the protocol of Postgres as a program needs, and knows the
//! answers to a few statements. It writes down what it was asked.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::thread;

/// The types that the answers use, by their numbers in Postgres.
const INT4: i32 = 23;
const TEXT: i32 = 25;

/// The number at the start of a request to stop a statement, in the place of a version.
const CANCEL: i32 = 80_877_102;

/// A server that runs during a test.
pub(crate) struct Server {
    address: SocketAddr,
    /// The commands and statements that came, each with its values.
    asked: Mutex<Vec<String>>,
    has_ended: AtomicBool,
    /// How often it was told to stop a statement.
    stops: Mutex<usize>,
    is_stopped: Condvar,
}

impl Server {
    /// Runs `test` with a server.
    pub(crate) fn during(test: impl FnOnce(&Server)) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server {
            address: listener.local_addr().unwrap(),
            asked: Mutex::new(Vec::new()),
            has_ended: AtomicBool::new(false),
            stops: Mutex::new(0),
            is_stopped: Condvar::new(),
        };
        thread::scope(|scope| {
            let end = End(&server);
            let server = &server;
            scope.spawn(move || {
                let is_open = |_: &io::Result<_>| !server.has_ended.load(Ordering::Acquire);
                for stream in listener.incoming().take_while(is_open) {
                    let client = Client::new(stream.unwrap(), server);
                    // A client that goes away ends its thread with an error.
                    scope.spawn(move || client.serve().ok());
                }
            });
            test(server);
            drop(end);
        });
    }

    pub(crate) fn url(&self) -> String {
        format!(
            "postgres://ada:secret@{}/shop?sslmode=disable",
            self.address
        )
    }

    pub(in crate::services) fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

/// Ends the server when the test ends, also by a panic.
struct End<'server>(&'server Server);

impl Drop for End<'_> {
    fn drop(&mut self) {
        self.0.has_ended.store(true, Ordering::Release);
        // The server waits for a connection, so it gets one.
        TcpStream::connect(self.0.address).ok();
    }
}

/// One connection.
struct Client<'server> {
    stream: TcpStream,
    server: &'server Server,
    /// The statements by the names that the client gave them.
    prepared: Vec<(Vec<u8>, String)>,
    /// A statement failed, so everything up to the next `Sync` is ignored.
    has_failed: bool,
    /// What it says when it waits for the next statement: `I`, `T` in a transaction, or `E` after
    /// a statement of it failed.
    status: u8,
}

impl Client<'_> {
    fn new(stream: TcpStream, server: &Server) -> Client<'_> {
        // Otherwise the second message of an answer waits until the first one was confirmed, for 40 ms.
        stream.set_nodelay(true).unwrap();
        Client {
            stream,
            server,
            prepared: Vec::new(),
            has_failed: false,
            status: b'I',
        }
    }

    fn note(&self, text: String) {
        self.server.asked.lock().unwrap().push(text);
    }

    fn serve(mut self) -> io::Result<()> {
        let start = self.content()?;
        if start.starts_with(&CANCEL.to_be_bytes()) {
            self.note("stop".to_owned());
            *self.server.stops.lock().unwrap() += 1;
            self.server.is_stopped.notify_all();
            return Ok(());
        }
        self.note("connection".to_owned());
        // Any password is right, and the key for `stop` is all zeros.
        self.send(b'R', &0_i32.to_be_bytes())?;
        self.send(b'K', &[0; 8])?;
        self.send(b'Z', b"I")?;
        loop {
            let mut kind = [0];
            self.stream.read_exact(&mut kind)?;
            let content = self.content()?;
            match kind[0] {
                b'X' => return Ok(()),
                b'S' => {
                    self.has_failed = false;
                    self.send(b'Z', &[self.status])?;
                }
                _ if self.has_failed => {}
                // Each connection begins with it, and no test is about it: that the server notices when the
                // program is gone.
                b'Q' if String::from_utf8_lossy(&content).contains("tcp_keepalives_idle") => {
                    self.send(b'C', b"DONE\0")?;
                    self.send(b'Z', &[self.status])?;
                }
                b'Q' => {
                    let text = until_zero(&content).0;
                    match text.as_str() {
                        "commit" | "rollback" => self.status = b'I',
                        // Also after `rollback to savepoint`.
                        _ => self.status = b'T',
                    }
                    self.note(text);
                    self.send(b'C', b"DONE\0")?;
                    self.send(b'Z', &[self.status])?;
                }
                b'P' => {
                    let (name, rest) = until_zero(&content);
                    self.prepared.push((name.into_bytes(), until_zero(rest).0));
                    self.send(b'1', &[])?;
                }
                b'D' if content.starts_with(b"S") => self.describe(&until_zero(&content[1..]).0)?,
                b'B' => self.bind(&content)?,
                b'C' => self.send(b'3', &[])?,
                // `Describe` of a portal and `Execute`: `bind` has answered already.
                _ => {}
            }
        }
    }

    /// The length and the content of a message.
    fn content(&mut self) -> io::Result<Vec<u8>> {
        let mut length = [0; 4];
        self.stream.read_exact(&mut length)?;
        let mut content = vec![0; usize::try_from(i32::from_be_bytes(length)).unwrap() - 4];
        self.stream.read_exact(&mut content)?;
        Ok(content)
    }

    fn send(&mut self, kind: u8, content: &[u8]) -> io::Result<()> {
        let length = i32::try_from(content.len() + 4).unwrap();
        let message = [&[kind], &length.to_be_bytes()[..], content].concat();
        self.stream.write_all(&message)
    }

    /// Says that a statement failed.
    fn fail(&mut self, fields: &[&str]) -> io::Result<()> {
        self.has_failed = true;
        if self.status == b'T' {
            self.status = b'E';
        }
        self.send(b'E', format!("{}\0\0", fields.join("\0")).as_bytes())
    }

    fn statement(&self, name: &str) -> String {
        let mut prepared = self.prepared.iter().rev();
        let found = prepared.find(|(known, _)| known == name.as_bytes());
        found.unwrap().1.clone()
    }

    /// Says that each statement with a value needs text, and that `select` gives three columns.
    fn describe(&mut self, name: &str) -> io::Result<()> {
        let text = self.statement(name);
        let count = i16::from(text.contains("$1"));
        let mut needs = count.to_be_bytes().to_vec();
        if count == 1 {
            needs.extend(TEXT.to_be_bytes());
        }
        self.send(b't', &needs)?;
        if !text.starts_with("select *") {
            return self.send(b'n', &[]);
        }
        let mut columns = 3_i16.to_be_bytes().to_vec();
        for (name, ty) in [("id", INT4), ("customer", TEXT), ("note", TEXT)] {
            columns.extend(name.as_bytes());
            // The end of the name, and no table and column that it comes from.
            columns.extend([0; 7]);
            columns.extend(ty.to_be_bytes());
            // The size, the modifier, and the form, which nobody reads.
            columns.extend([0; 8]);
        }
        self.send(b'T', &columns)
    }

    /// Runs a statement with its value.
    fn bind(&mut self, content: &[u8]) -> io::Result<()> {
        let (_, rest) = until_zero(content);
        let (name, rest) = until_zero(rest);
        let value = value(rest);
        let text = self.statement(&name);
        self.note(match &value {
            Some(value) => format!("{text} [{value}]"),
            None => text.clone(),
        });
        self.send(b'2', &[])?;
        if text == "select sleep" {
            // It runs until the client wants it to stop.
            let stops = self.server.stops.lock().unwrap();
            let before = *stops;
            drop(
                self.server
                    .is_stopped
                    .wait_while(stops, |stops| *stops == before),
            );
            return self.fail(&["SERROR", "C57014", "Mcanceling statement"]);
        }
        if value.as_deref() == Some("rejected") {
            let detail = format!("D{}", "the value secret");
            let fields = ["SERROR", "CP0001", "Mrefused", detail.as_str()];
            return self.fail(&fields);
        }
        if value.as_deref() == Some("twice") {
            let fields = [
                "SERROR",
                "C23505",
                "Mduplicate key",
                "torders",
                "norders_customer_key",
            ];
            return self.fail(&fields);
        }
        if text.starts_with("select") {
            let mut row = 3_i16.to_be_bytes().to_vec();
            row.extend(4_i32.to_be_bytes());
            row.extend(7_i32.to_be_bytes());
            row.extend(3_i32.to_be_bytes());
            row.extend(b"Ada");
            row.extend((-1_i32).to_be_bytes());
            self.send(b'D', &row)?;
            return self.send(b'C', b"SELECT 1\0");
        }
        self.send(b'C', b"INSERT 0 1\0")
    }
}

/// The text before the first zero, and what comes after it.
fn until_zero(content: &[u8]) -> (String, &[u8]) {
    let end = content.iter().position(|byte| *byte == 0).unwrap();
    let text = String::from_utf8(content[..end].to_vec()).unwrap();
    (text, &content[end + 1..])
}

/// The only value of a `Bind` message after the names, if it has one.
fn value(content: &[u8]) -> Option<String> {
    let short = |at: usize| usize::from(u16::from_be_bytes([content[at], content[at + 1]]));
    let forms = short(0);
    let values = 2 + 2 * forms;
    if short(values) == 0 {
        return None;
    }
    let length = short(values + 4);
    let start = values + 6;
    Some(String::from_utf8(content[start..start + length].to_vec()).unwrap())
}
