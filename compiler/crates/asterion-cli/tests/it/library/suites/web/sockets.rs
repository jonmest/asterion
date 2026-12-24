//! Web sockets: frames by the rules of RFC 6455. They are what the Autobahn test suite looks at,
//! which is a program for Python 2 in a container: `just autobahn` runs that one.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

use crate::library::suites::cases::{Answer, Case, Right};
use crate::library::suites::program::{self, Target};
use crate::library::suites::report::{self, Suite};

use super::http::Server;

/// What asks for a web socket, with the key of RFC 6455.
const ASKING: &str = "GET / HTTP/1.1\r\nHost: a\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                      Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n";

const CONTINUED: u8 = 0;
const TEXT: u8 = 1;
const BYTES: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

/// The bit of the first byte that says that a frame is the last one of its message.
const LAST: u8 = 128;

/// A frame of a client, with the mask 1, 2, 3, 4.
fn frame(first: u8, content: &[u8]) -> Vec<u8> {
    let mut frame = vec![first];
    match content.len() {
        size @ 0..=125 => frame.push(128 + u8::try_from(size).unwrap()),
        size @ 126..=65535 => {
            frame.push(128 + 126);
            frame.extend(u16::try_from(size).unwrap().to_be_bytes());
        }
        size => {
            frame.push(128 + 127);
            frame.extend(u64::try_from(size).unwrap().to_be_bytes());
        }
    }
    frame.extend([1, 2, 3, 4]);
    let masked = content.iter().zip([1, 2, 3, 4].iter().cycle());
    frame.extend(masked.map(|(byte, mask)| byte ^ mask));
    frame
}

/// The whole frame of a message.
fn whole(kind: u8, content: &[u8]) -> Vec<u8> {
    frame(LAST | kind, content)
}

fn close(code: u16, reason: &[u8]) -> Vec<u8> {
    whole(CLOSE, &[&code.to_be_bytes(), reason].concat())
}

/// What a client sends, and what has to come back.
struct Exchange {
    name: String,
    sent: Vec<u8>,
    right: String,
}

impl Exchange {
    fn new(name: impl Into<String>, sent: Vec<u8>, right: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            sent,
            right: right.into(),
        }
    }
}

/// Frames that are right, and what comes back: each frame as its kind, the number of its bytes, and
/// the first of them.
fn right() -> Vec<Exchange> {
    let end = || close(1000, b"");
    let mut cases = Vec::new();
    let mut add = |name: &str, frames: &[Vec<u8>], right: &str| {
        let frames = [frames, &[end()]].concat().concat();
        cases.push(Exchange::new(name, frames, format!("{right}close 1000")));
    };
    for size in [0, 1, 125, 126, 127, 128, 65535, 65536, 100_000] {
        let start = "a".repeat(size.min(8));
        for (name, kind) in [("text", TEXT), ("bytes", BYTES)] {
            let label = format!("{name} of {size} bytes");
            add(
                &label,
                &[whole(kind, &vec![b'a'; size])],
                &format!("{name} {size} {start}, "),
            );
        }
    }
    let half = "é".as_bytes();
    add("ping", &[whole(PING, b"abc")], "pong 3 abc, ");
    add(
        "ping of 125 bytes",
        &[whole(PING, &[b'a'; 125])],
        "pong 125 aaaaaaaa, ",
    );
    add(
        "pong that nobody asked for",
        &[whole(PONG, b"abc"), whole(TEXT, b"x")],
        "text 1 x, ",
    );
    add(
        "text in three frames with a ping between them",
        &[
            frame(TEXT, b"ab"),
            whole(PING, b"p"),
            frame(CONTINUED, b""),
            whole(CONTINUED, b"cd"),
        ],
        "pong 1 p, text 4 abcd, ",
    );
    add(
        "a letter in two frames",
        &[frame(TEXT, &half[..1]), whole(CONTINUED, &half[1..])],
        "text 2 é, ",
    );
    add(
        "bytes that are no text",
        &[whole(BYTES, &[0xff])],
        "bytes 1 \u{fffd}, ",
    );
    cases.push(Exchange::new(
        "close without a code",
        whole(CLOSE, b""),
        "close",
    ));
    for code in [1000, 1001, 1003, 1007, 1011, 3000, 3999, 4000, 4999] {
        let name = format!("close with {code}");
        cases.push(Exchange::new(name, close(code, b"bye"), "close"));
    }
    cases
}

/// Frames that are wrong, and the code that the server has to close with.
fn wrong() -> Vec<Exchange> {
    let mut long = whole(TEXT, &[b'a'; 126]);
    long.splice(1..4, [128 + 127, 0, 0, 0, 0, 0, 0, 0, 126]);
    let mut endless = frame(LAST | BYTES, &vec![b'a'; 65536]);
    endless[2] = 128;
    let frames = [
        (
            "a continued frame without a start",
            whole(CONTINUED, b"a"),
            1002,
        ),
        (
            "a second start",
            [frame(TEXT, b"a"), whole(TEXT, b"b")].concat(),
            1002,
        ),
        (
            "the first reserved bit",
            frame(LAST | 64 | TEXT, b"a"),
            1002,
        ),
        (
            "the second reserved bit",
            frame(LAST | 32 | TEXT, b"a"),
            1002,
        ),
        (
            "the third reserved bit",
            frame(LAST | 16 | TEXT, b"a"),
            1002,
        ),
        ("the reserved kind 3", whole(3, b"a"), 1002),
        ("the reserved kind 7", whole(7, b""), 1002),
        ("the reserved kind 11", whole(11, b""), 1002),
        ("the reserved kind 15", whole(15, b""), 1002),
        ("a ping of 126 bytes", whole(PING, &[b'a'; 126]), 1002),
        ("a ping in two frames", frame(PING, b"a"), 1002),
        ("a close in two frames", frame(CLOSE, &[3, 232]), 1002),
        ("a frame without a mask", vec![LAST | TEXT, 1, b'a'], 1002),
        ("a length that is written too long", long, 1002),
        ("a length above 2^63", endless, 1002),
        ("a close with one byte", whole(CLOSE, &[3]), 1002),
    ];
    let codes = [
        0, 999, 1004, 1005, 1006, 1015, 1016, 1100, 2000, 2999, 5000, 65535,
    ];
    let codes = codes.map(|code| {
        let name = format!("a close with {code}");
        Exchange::new(name, close(code, b""), "close 1002")
    });
    let frames =
        frames.map(|(name, frames, code)| Exchange::new(name, frames, format!("close {code}")));
    frames.into_iter().chain(codes).collect()
}

/// Text that is not UTF-8, and a message that is larger than the server takes. Each has a code of
/// its own.
fn wrong_messages() -> Vec<Exchange> {
    let messages = [
        ("text that is not UTF-8", whole(TEXT, &[0xff]), 1007),
        ("text that ends in a letter", whole(TEXT, &[0xc3]), 1007),
        (
            "text with half of a pair",
            whole(TEXT, &[0xed, 0xa0, 0x80]),
            1007,
        ),
        (
            "text with a letter that is too long",
            whole(TEXT, &[0xc0, 0xaf]),
            1007,
        ),
        (
            "text above U+10FFFF",
            whole(TEXT, &[0xf4, 0x90, 0x80, 0x80]),
            1007,
        ),
        (
            "a close whose reason is not UTF-8",
            close(1000, &[0xff]),
            1007,
        ),
        (
            "a message of 100001 bytes",
            whole(BYTES, &vec![b'a'; 100_001]),
            1009,
        ),
    ];
    let messages =
        messages.map(|(name, frames, code)| Exchange::new(name, frames, format!("close {code}")));
    messages.into()
}

/// Requests that ask for a web socket, and the status that they get.
fn asking() -> Vec<Exchange> {
    let changed = [
        ("the usual request", "Host: a", "Host: a", "101"),
        (
            "names in small letters",
            "Sec-WebSocket-Key",
            "sec-websocket-key",
            "101",
        ),
        (
            "two words in connection",
            "Connection: Upgrade",
            "Connection: keep-alive, upgrade",
            "101",
        ),
        (
            "a page of the same site",
            "Host: a",
            "Host: a\r\nOrigin: http://a",
            "101",
        ),
        (
            "a page of another site",
            "Host: a",
            "Host: a\r\nOrigin: http://b",
            "403",
        ),
        ("an older version", "Version: 13", "Version: 8", "426"),
        ("no key", "Sec-WebSocket-Key", "X-Key", "426"),
        (
            "a key of 15 bytes",
            "dGhlIHNhbXBsZSBub25jZQ==",
            "dGhlIHNhbXBsZSBub25j",
            "426",
        ),
        ("no upgrade", "Upgrade: websocket", "X-A: b", "426"),
        ("another method", "GET /", "POST /", "405"),
    ];
    let changed = changed.map(|(name, from, to, status)| {
        Exchange::new(name, ASKING.replace(from, to).into_bytes(), status)
    });
    changed.into()
}

fn suite() -> Suite {
    let frames = right().into_iter().chain(wrong()).chain(wrong_messages());
    let frames = frames.map(|Exchange { name, sent, right }| {
        let right = match right.as_str() {
            // The server may send a code back, or none.
            "close" => Right::Checked(Box::new(|given| {
                (!given.starts_with("close")).then(|| format!("gives {given}"))
            })),
            _ => Right::Text(right),
        };
        Case::new(name, &[ASKING.as_bytes(), &sent], right)
    });
    let asking = asking().into_iter().map(|Exchange { name, sent, right }| {
        Case::new(name, &[&sent, b"only the status"], Right::Text(right))
    });
    Suite {
        name: "sockets",
        in_pages: false,
        cases: frames.chain(asking).collect(),
    }
}

/// Asks for a socket, sends the frames, and gives what the server sends until it ends.
fn ask(address: &str, request: &[u8], frames: &[u8]) -> Answer {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    stream.write_all(request).unwrap();
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|count| count == 1) {
        head.extend(byte);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let status = head.split(' ').nth(1).unwrap_or("nothing").to_owned();
    if frames == b"only the status" {
        return Answer::Ok(status);
    }
    assert!(head.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="), "{head}");
    let mut sending = stream.try_clone().unwrap();
    let mut received = Vec::new();
    thread::scope(|scope| {
        // The server stops to read when something is wrong.
        scope.spawn(move || drop(sending.write_all(frames)));
        drop(stream.read_to_end(&mut received));
    });
    Answer::Ok(shown(&received).join(", "))
}

/// Frames of a server, which have no mask.
fn shown(bytes: &[u8]) -> Vec<String> {
    let mut frames = Vec::new();
    let mut rest = bytes;
    while let [first, size, after @ ..] = rest {
        let more = match size {
            126 => 2,
            127 => 8,
            _ => 0,
        };
        let number = |bytes: &[u8]| {
            bytes
                .iter()
                .fold(0, |value, byte| value * 256 + usize::from(*byte))
        };
        let Some((length, after)) = after.split_at_checked(more) else {
            break;
        };
        let length = if more == 0 {
            usize::from(*size)
        } else {
            number(length)
        };
        let Some((content, next)) = after.split_at_checked(length) else {
            break;
        };
        let start = String::from_utf8_lossy(content.get(..8).unwrap_or(content)).into_owned();
        frames.push(match first {
            0x81 => format!("text {length} {start}"),
            0x82 => format!("bytes {length} {start}"),
            0x8a => format!("pong {length} {start}"),
            0x88 if length < 2 => "close".to_owned(),
            0x88 => format!("close {}", number(&content[..2])),
            other => format!("a frame that begins with {other}"),
        });
        rest = next;
    }
    frames
}

// [PRG-63], [PRG-190]
#[test]
fn web_sockets_in_native_programs() {
    let suite = suite();
    let program = program::build("sockets", Target::Native);
    let server = Server::start(&program, &[]);
    let answers = suite.cases.iter().map(|case| match &case.fields[..] {
        [request, frames] => ask(&server.address, request, frames),
        _ => panic!("{} has no frames", case.name),
    });
    let answers: Vec<Answer> = answers.collect();
    report::compare(&suite, Target::Native, &answers, &program);
}
