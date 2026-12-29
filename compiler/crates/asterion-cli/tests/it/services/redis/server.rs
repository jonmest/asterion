//! A server that speaks the protocol of Redis and does what the first key tells it to, such as to say
//! nothing or to close the connection in the middle of a reply.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::Duration;

/// A server that runs during a test.
pub(super) struct Server {
    address: SocketAddr,
    has_ended: AtomicBool,
    connections: AtomicUsize,
    commands: Mutex<Vec<String>>,
    meeting: Meeting,
}

/// Lets nobody go on before three connections wait at it. Who waits too long goes away: if one of three never
/// came, the other two would stand in the way of the next three for ever.
#[derive(Default)]
struct Meeting {
    /// How many wait, and how many times three have met.
    state: Mutex<(usize, usize)>,
    changed: Condvar,
}

impl Meeting {
    /// Whether three have met. A program waits 400 ms for the answer.
    fn wait(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        state.0 += 1;
        if state.0 == 3 {
            *state = (0, state.1 + 1);
            self.changed.notify_all();
            return true;
        }
        let met = state.1;
        let longest = Duration::from_millis(300);
        let waited = self
            .changed
            .wait_timeout_while(state, longest, |state| state.1 == met);
        let (mut state, _) = waited.unwrap();
        if state.1 == met {
            state.0 -= 1;
        }
        state.1 != met
    }
}

/// What becomes of a connection after a command.
enum Next {
    /// The server answers and goes on.
    Answer(String),
    /// It says something, and more a moment later.
    Twice(&'static str, &'static str),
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
            meeting: Meeting::default(),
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

    /// Somebody comes alone to where three have to meet, and goes away again.
    pub(super) fn is_visited_by_one(&self) {
        let mut one = TcpStream::connect(self.address).unwrap();
        one.write_all(b"*2\r\n$3\r\nget\r\n$4\r\nmeet\r\n").unwrap();
        thread::sleep(Duration::from_millis(50));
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
                Next::Twice(first, second) => {
                    stream.write_all(first.as_bytes())?;
                    thread::sleep(Duration::from_millis(50));
                    stream.write_all(second.as_bytes())?;
                }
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
            // A message that comes in two parts, the second one much later or never.
            "split" if count == 1 => {
                return Next::Twice(
                    "*3\r\n$9\r\nsubscribe\r\n$5\r\nsplit\r\n:1\r\n",
                    "*3\r\n$7\r\nmessage\r\n$5\r\nsplit\r\n$99\r\nhal",
                );
            }
            "split" => {
                return Next::Twice(
                    "*3\r\n$9\r\nsubscribe\r\n$5\r\nsplit\r\n:1\r\n",
                    "*3\r\n$7\r\nmessage\r\n$5\r\nsplit\r\n$5\r\nwhole\r\n",
                );
            }
            "half" => return Next::Last("$5\r\nhal"),
            "slow" => {
                thread::sleep(Duration::from_millis(1));
                "$2\r\nok\r\n"
            }
            "pause" => {
                thread::sleep(Duration::from_millis(500));
                "$2\r\nok\r\n"
            }
            "meet" => {
                if !self.meeting.wait() {
                    return Next::Silence;
                }
                "$3\r\nmet\r\n"
            }
            "large" => "$99999999999999\r\n",
            "wrong" => "hello\r\n",
            "deep" => return Next::Answer("*1\r\n".repeat(1000)),
            "readonly" => "-READONLY You can't write against a read only replica.\r\n",
            "script" | "typed" | "lua" => refusal_of_script(key),
            "moment" => {
                "-UNBLOCKED force unblock from blocking operation, instance state changed\r\n"
            }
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

/// How Redis 6.2 says that a script failed: because the server only reads, because a value has another
/// type, or for a mistake in the script.
fn refusal_of_script(key: &str) -> &'static str {
    match key {
        "script" => {
            "-ERR Error running script (call to f_ee5b): @user_script:1: @user_script: 1: \
             -READONLY You can't write against a read only replica.\r\n"
        }
        "typed" => {
            "-ERR Error running script (call to f_9cd9): @user_script:1: \
             WRONGTYPE Operation against a key holding the wrong kind of value\r\n"
        }
        _ => {
            "-ERR Error running script (call to f_1): @user_script:1: user_script:1: \
             attempt to compare nil with number\r\n"
        }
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
