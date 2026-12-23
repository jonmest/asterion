//! A server that speaks the protocol of Redis and does what the first key tells it to, such as to say
//! nothing or to close the connection in the middle of a reply.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Barrier, Mutex};
use std::thread;
use std::time::Duration;

/// A server that runs during a test.
pub(super) struct Server {
    address: SocketAddr,
    has_ended: AtomicBool,
    connections: AtomicUsize,
    commands: Mutex<Vec<String>>,
    /// Lets nobody go on before three connections wait at it.
    meeting: Barrier,
}

/// What becomes of a connection after a command.
enum Next {
    /// The server answers and goes on.
    Answer(String),
    /// It answers and closes the connection.
    Last(&'static str),
    /// It says nothing until the program closes the connection.
    Silence,
}

impl Server {
    /// Runs `test` with a server.
    pub(super) fn during(test: impl FnOnce(&Server)) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server {
            address: listener.local_addr().unwrap(),
            has_ended: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
            commands: Mutex::new(Vec::new()),
            meeting: Barrier::new(3),
        };
        thread::scope(|scope| {
            let end = End(&server);
            let server = &server;
            scope.spawn(move || {
                let is_open = |_: &io::Result<_>| !server.has_ended.load(Ordering::Acquire);
                for stream in listener.incoming().take_while(is_open) {
                    let stream = stream.unwrap();
                    // A program that goes away ends its thread with an error.
                    scope.spawn(move || server.serve(&stream).ok());
                }
            });
            test(server);
            drop(end);
        });
    }

    pub(super) fn url(&self) -> String {
        format!("redis://{}", self.address)
    }

    /// The commands without those that a program sends by itself, in the order in which they came.
    pub(super) fn commands(&self) -> Vec<String> {
        self.commands.lock().unwrap().clone()
    }

    fn serve(&self, mut stream: &TcpStream) -> io::Result<()> {
        self.connections.fetch_add(1, Ordering::SeqCst);
        let mut reader = BufReader::new(stream);
        while let Some(parts) = read_command(&mut reader) {
            match self.next(&parts) {
                Next::Answer(reply) => stream.write_all(reply.as_bytes())?,
                Next::Last(reply) => {
                    stream.write_all(reply.as_bytes())?;
                    break;
                }
                Next::Silence => {
                    io::copy(&mut reader, &mut io::sink())?;
                    break;
                }
            }
        }
        stream.shutdown(Shutdown::Both)
    }

    /// What the server does with a command.
    fn next(&self, parts: &[String]) -> Next {
        let Some(key) = parts.get(1) else {
            return Next::Answer("+PONG\r\n".to_owned());
        };
        let text = parts.join(" ");
        let count = {
            let mut commands = self.commands.lock().unwrap();
            commands.push(text.clone());
            commands.iter().filter(|command| **command == text).count()
        };
        let reply = match key.as_str() {
            "mute" => return Next::Silence,
            "cut" => return Next::Last(""),
            "once" if count == 1 => return Next::Last(""),
            "half" => return Next::Last("$5\r\nhal"),
            "slow" => {
                thread::sleep(Duration::from_millis(1));
                "$2\r\nok\r\n"
            }
            "meet" => {
                self.meeting.wait();
                "$3\r\nmet\r\n"
            }
            "large" => "$99999999999999\r\n",
            "wrong" => "hello\r\n",
            "deep" => return Next::Answer("*1\r\n".repeat(1000)),
            "readonly" => "-READONLY You can't write against a read only replica.\r\n",
            "unknown" => {
                "-ERR unknown command 'nosuch', with args beginning with: 'unknown' '4111'\r\n"
            }
            "moved" => "-MOVED 1234 10.0.0.7:6379\r\n",
            "connections" => {
                return Next::Answer(format!(":{}\r\n", self.connections.load(Ordering::SeqCst)));
            }
            _ => "$2\r\nok\r\n",
        };
        Next::Answer(reply.to_owned())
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

/// The next command, or `None` at the end.
fn read_command(reader: &mut impl BufRead) -> Option<Vec<String>> {
    let count = read_number(reader, '*')?;
    let mut parts = Vec::new();
    for _ in 0..count {
        let length = read_number(reader, '$')?;
        let mut part = vec![0; length + 2];
        reader.read_exact(&mut part).ok()?;
        part.truncate(length);
        parts.push(String::from_utf8_lossy(&part).into_owned());
    }
    Some(parts)
}

fn read_number(reader: &mut impl BufRead, kind: char) -> Option<usize> {
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    line.trim_end().strip_prefix(kind)?.parse().ok()
}
