//! Servers of HTTP/1.1: raw requests by the rules of RFC 9112, above all those that two programs in
//! a row read differently, so that one of them smuggles a second request past the other. After each
//! comes a usual request on the same connection: if its answer is not there, or another one is, the
//! server has read something else than what was sent.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::library::suites::cases::{Answer, Case, Right};
use crate::library::suites::program::{self, Target};
use crate::library::suites::report::{self, Suite};
use crate::library::suites::upstream;

/// The request that comes after each case.
const AFTER: &str = "GET /after HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n";

/// What the server says to it.
const ANSWER: &str = "GET /after []";

/// How long nothing may come before the server counts as one that waits for more.
const MOST_WAITING: Duration = Duration::from_secs(1);

/// The server of `http/ours.ast`, until the test ends.
pub(super) struct Server {
    child: Child,
    pub(super) address: String,
}

impl Server {
    pub(super) fn start(program: &Path, arguments: &[&Path]) -> Self {
        let mut command = Command::new(program);
        let mut child = command
            .args(arguments)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut address = String::new();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        output.read_line(&mut address).unwrap();
        let server = Self {
            child,
            address: address.trim_end().to_owned(),
        };
        // It prints its address shortly before it listens.
        for _ in 0..100 {
            if TcpStream::connect(&server.address).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        server
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

/// `right` of a case has the bodies that have to come, `null` for a request that has to be refused,
/// `or refused` with the bodies before the server closes the connection if it does not refuse, or
/// `any` where RFC 9112 leaves it open: then the server only has to go on with the right request.
fn suite() -> Suite {
    let list: Vec<Value> = serde_json::from_str(&upstream::text("http/requests.json")).unwrap();
    let cases = list.into_iter().map(|case| {
        let text = |name: &str| case.get(name).and_then(Value::as_str).unwrap().to_owned();
        let right = case.get("right").unwrap();
        let right = match right.as_array() {
            Some(bodies) => {
                let bodies = bodies.iter().map(|body| body.as_str().unwrap());
                let all: Vec<&str> = bodies.chain([ANSWER]).collect();
                Right::Text(all.join("\n"))
            }
            None if right.is_null() => Right::Refused,
            None if right.is_object() => {
                let bodies = right.get("or refused").unwrap();
                let bodies: Vec<String> = serde_json::from_value(bodies.clone()).unwrap();
                Right::RefusedOr(bodies.join("\n"))
            }
            None => Right::Checked(Box::new(|given| {
                (!given.ends_with(ANSWER)).then(|| "loses the request after it".to_owned())
            })),
        };
        Case::new(text("name"), &[&bytes(&text("send"))], right)
    });
    Suite {
        name: "http",
        in_pages: false,
        cases: cases.collect(),
    }
}

/// The bytes of a request, whose characters are all below 256, with what is too long for the list.
fn bytes(text: &str) -> Vec<u8> {
    let many: Vec<String> = (0..10_000)
        .map(|number| format!("X-{number}: b\r\n"))
        .collect();
    let text = text
        .replace("LONG\r\n", &format!("X-A: {}\r\n", "b".repeat(1 << 20)))
        .replace("MANY\r\n", &many.concat())
        .replace("/PATH ", &format!("/{} ", "b".repeat(100_000)));
    let bytes = text
        .chars()
        .map(|one| u8::try_from(u32::from(one)).unwrap());
    bytes.collect()
}

/// Sends a request and the one after it, and gives what comes: the body of each answer with 200 and
/// the status of each other one. It counts as refused if the last answer is a refusal, or none came.
fn ask(address: &str, request: &[u8]) -> Answer {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(MOST_WAITING)).unwrap();
    let mut sending = stream.try_clone().unwrap();
    let whole = [request, AFTER.as_bytes()].concat();
    let mut received = Vec::new();
    let waits = thread::scope(|scope| {
        scope.spawn(move || {
            // A server that refuses the request does not read all of it.
            drop(sending.write_all(&whole));
        });
        let waits = receive(&mut stream, &mut received);
        drop(stream.shutdown(Shutdown::Both));
        waits
    });
    let mut answers = answers(&String::from_utf8_lossy(&received));
    let is_refusal = |answer: &String| answer.len() == 3 && !answer.starts_with('1');
    if waits {
        answers.push("and waits for more".to_owned());
    } else if answers.iter().all(is_refusal) {
        return Answer::Refused(answers.join("\n"));
    }
    Answer::Ok(answers.join("\n"))
}

/// Reads until the server closes the connection. True if it does not, and nothing more comes.
fn receive(stream: &mut TcpStream, received: &mut Vec<u8>) -> bool {
    let mut part = [0; 4096];
    loop {
        match stream.read(&mut part) {
            Ok(0) => return false,
            Ok(count) => received.extend(&part[..count]),
            Err(problem) => return problem.kind() == ErrorKind::WouldBlock,
        }
    }
}

fn answers(text: &str) -> Vec<String> {
    let mut answers = Vec::new();
    let mut rest = text;
    while let Some((head, after)) = rest.split_once("\r\n\r\n") {
        let status = head.split(' ').nth(1).unwrap_or("nothing").to_owned();
        let lines = head.lines().map(str::to_ascii_lowercase);
        let mut lengths = lines.filter_map(|line| {
            let length = line.strip_prefix("content-length:")?;
            length.trim().parse::<usize>().ok()
        });
        let (body, next) = after
            .split_at_checked(lengths.next().unwrap_or(0))
            .unwrap_or((after, ""));
        answers.push(if status == "200" {
            body.to_owned()
        } else {
            status
        });
        rest = next;
    }
    answers
}

#[test]
fn http_1_in_native_programs() {
    let suite = suite();
    let program = program::build("http", Target::Native);
    let server = Server::start(&program, &[]);
    let address = server.address.as_str();
    let size = suite.cases.len().div_ceil(8);
    let requests: Vec<&[u8]> = (suite.cases.iter())
        .map(|case| case.fields[0].as_slice())
        .collect();
    let answers: Vec<Answer> = thread::scope(|scope| {
        let parts = requests.chunks(size).map(|part| {
            let ask_all = move || part.iter().map(|one| ask(address, one)).collect::<Vec<_>>();
            scope.spawn(ask_all)
        });
        let parts: Vec<_> = parts.collect();
        let answers = parts.into_iter().map(|part| part.join().unwrap());
        answers.flatten().collect()
    });
    report::compare(&suite, Target::Native, &answers, &program);
}
