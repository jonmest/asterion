//! A server that speaks the protocol of S3 and does what the key of a request tells it to, such as to close the
//! connection in the middle of an object.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

/// A server that runs during a test.
pub(super) struct Server {
    address: SocketAddr,
    has_ended: AtomicBool,
    requests: Mutex<Vec<Request>>,
}

/// What a client sent.
#[derive(Clone)]
struct Request {
    method: String,
    /// The path after the bucket, with the query.
    path: String,
    headers: String,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.lines().find_map(|line| {
            let (found, value) = line.split_once(": ")?;
            found.eq_ignore_ascii_case(name).then_some(value)
        })
    }

    /// The method and the path.
    fn line(&self) -> String {
        format!("{} {}", self.method, self.path)
    }
}

/// What the server says.
struct Reply {
    head: String,
    body: Vec<u8>,
    /// Closes the connection after this many bytes of the body.
    cut: Option<usize>,
}

impl Reply {
    fn new(status: u16, headers: &str, body: &[u8]) -> Reply {
        let head = format!(
            "HTTP/1.1 {status} x\r\ncontent-length: {}\r\n{headers}\r\n",
            body.len()
        );
        Reply {
            head,
            body: body.to_vec(),
            cut: None,
        }
    }

    fn failure(status: u16, code: &str) -> Reply {
        let text = format!("<Error><Code>{code}</Code><Message>it &amp; that</Message></Error>");
        Reply::new(status, "content-type: application/xml\r\n", text.as_bytes())
    }
}

/// The object that is cut.
pub(super) const LONG: usize = 200_000;

/// After how many bytes.
const CUT: usize = 70_000;

/// The mark by which a client knows its own write.
const MARK: &str = "x-amz-meta-asterion-write";

impl Server {
    /// Runs `test` with a server.
    pub(super) fn during(test: impl FnOnce(&Server)) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server {
            address: listener.local_addr().unwrap(),
            has_ended: AtomicBool::new(false),
            requests: Mutex::new(Vec::new()),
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
        format!("http://{}", self.address)
    }

    /// The method and the path of each request for a key, in the order in which they came.
    pub(super) fn asked(&self, key: &str) -> Vec<String> {
        let requests = self.requests.lock().unwrap();
        let lines = requests.iter().map(Request::line);
        lines
            .filter(|line| line.split([' ', '?']).nth(1) == Some(key))
            .collect()
    }

    /// Everything that came, as text.
    pub(super) fn heard(&self) -> String {
        let requests = self.requests.lock().unwrap();
        let texts = requests
            .iter()
            .map(|request| format!("{}\n{}", request.line(), request.headers));
        texts.collect()
    }

    fn serve(&self, mut stream: &TcpStream) -> io::Result<()> {
        let mut reader = BufReader::new(stream);
        while let Some(request) = read(&mut reader) {
            let count = {
                let mut requests = self.requests.lock().unwrap();
                let is_same = |other: &&Request| other.line() == request.line();
                let count = requests.iter().filter(is_same).count();
                requests.push(request.clone());
                count
            };
            let Some(reply) = self.reply(&request, count) else {
                break;
            };
            stream.write_all(reply.head.as_bytes())?;
            if request.method == "HEAD" {
                continue;
            }
            stream.write_all(&reply.body[..reply.cut.unwrap_or(reply.body.len())])?;
            if reply.cut.is_some() {
                break;
            }
        }
        stream.shutdown(Shutdown::Both)
    }

    /// What the server answers, or `None` if it closes the connection. `before` is how often the same was asked
    /// already.
    fn reply(&self, request: &Request, before: usize) -> Option<Reply> {
        let (key, query) = request.path.split_once('?').unwrap_or((&request.path, ""));
        let method = request.method.as_str();
        let done = || Reply::new(200, "etag: \"v1\"\r\n", b"");
        Some(match (key, method) {
            ("changed", _) if request.header("if-match").is_some() => {
                Reply::failure(412, "PreconditionFailed")
            }
            ("cut" | "changed", _) => long(request, None),
            ("stuck", _) => long(request, Some(0)),
            ("damaged", _) => {
                // The digest of `tea`.
                let digest = "qfdNHsNuvesto/blhoCQzSotILPcynti9gMEsdPZ70I=";
                let headers = format!("etag: \"v1\"\r\nx-amz-checksum-sha256: {digest}\r\n");
                Reply::new(200, &headers, b"tee")
            }
            ("busy", _) if before < 2 => Reply::failure(503, "SlowDown"),
            ("away", _) => Reply::failure(500, "InternalError"),
            ("silent", _) => {
                thread::sleep(Duration::from_secs(1));
                return None;
            }
            ("slow", _) => {
                thread::sleep(Duration::from_millis(500));
                Reply::new(200, "etag: \"v1\"\r\n", b"tea")
            }
            ("ours" | "theirs", "HEAD") if before == 0 => Reply::failure(404, "NoSuchKey"),
            ("ours" | "theirs", "GET") => Reply::failure(404, "NoSuchKey"),
            ("ours", "HEAD") => {
                let mark = self.first_mark(key);
                Reply::new(200, &format!("etag: \"v1\"\r\n{MARK}: {mark}\r\n"), b"")
            }
            ("ours" | "theirs", "PUT") if before == 0 => return None,
            ("ours" | "theirs", "PUT") => Reply::failure(412, "PreconditionFailed"),
            ("theirs", _) => Reply::new(200, &format!("etag: \"v1\"\r\n{MARK}: x\r\n"), b""),
            ("clock", _) if before == 0 => {
                // The program thinks that it is much earlier.
                let mut reply = Reply::failure(403, "RequestTimeTooSkewed");
                reply.head =
                    reply
                        .head
                        .replacen("\r\n", "\r\ndate: Fri, 01 Jan 2100 00:00:00 GMT\r\n", 1);
                reply
            }
            ("clock", _) if !request.headers.contains("x-amz-date: 21000101T") => {
                Reply::failure(403, "RequestTimeTooSkewed")
            }
            ("over", _) => Reply::failure(400, "ExpiredToken"),
            ("moved", _) => Reply::new(307, "location: /elsewhere/secret\r\n", b""),
            ("large" | "refused", _) => self.reply_about_parts(request, before),
            ("", _) => list(query),
            _ => done(),
        })
    }

    /// What it answers about an object in parts, whose second part fails.
    fn reply_about_parts(&self, request: &Request, before: usize) -> Reply {
        let (key, query) = request.path.split_once('?').unwrap_or((&request.path, ""));
        match (key, request.method.as_str()) {
            (_, "POST") if query.starts_with("uploads") => Reply::new(
                200,
                "",
                b"<InitiateMultipartUploadResult><UploadId>u 1</UploadId></InitiateMultipartUploadResult>",
            ),
            ("large", "PUT") if query.contains("partNumber=2&") && before == 0 => {
                Reply::failure(500, "InternalError")
            }
            ("refused", "PUT") if query.contains("partNumber=2&") => {
                Reply::failure(403, "AccessDenied")
            }
            (_, "POST") if before == 0 => Reply::failure(200, "InternalError"),
            (_, "POST") => self.finished(request),
            _ => Reply::new(200, "etag: \"v1\"\r\n", b""),
        }
    }

    /// The mark in the first request that wrote an object.
    fn first_mark(&self, key: &str) -> String {
        let requests = self.requests.lock().unwrap();
        let mut writes = requests.iter().filter(|request| request.path == key);
        let mark = writes.find_map(|request| request.header(MARK));
        mark.unwrap_or_default().to_owned()
    }

    /// Whether the parts of an upload came whole, each once more or less, and are listed in their order.
    fn finished(&self, request: &Request) -> Reply {
        let requests = self.requests.lock().unwrap();
        let sizes: Vec<usize> = (1..=3)
            .map(|number| {
                let start = format!("large?partNumber={number}&");
                let mut parts = requests
                    .iter()
                    .rev()
                    .filter(|part| part.path.starts_with(&start));
                parts.next().map_or(0, |part| part.body.len())
            })
            .collect();
        let list = String::from_utf8_lossy(&request.body);
        let order: Vec<&str> = list.split("<PartNumber>").skip(1).collect();
        let is_right = order
            .iter()
            .zip(["1<", "2<", "3<"])
            .all(|(part, start)| part.starts_with(start));
        if sizes == [8 << 20, 8 << 20, 3] && order.len() == 3 && is_right {
            Reply::new(200, "", b"<CompleteMultipartUploadResult/>")
        } else {
            Reply::failure(400, "InvalidPart")
        }
    }
}

/// The long object, or the part of it that is asked for, which ends too early.
fn long(request: &Request, cut: Option<usize>) -> Reply {
    let all: Vec<u8> = (0..LONG).map(|at| b"abcdefghij"[at % 10]).collect();
    let range = request.header("range").and_then(|range| {
        let (first, last) = range.strip_prefix("bytes=")?.split_once('-')?;
        Some((first.parse::<usize>().ok()?, last.parse::<usize>().ok()?))
    });
    let mut reply = match range {
        Some((first, last)) => Reply::new(
            206,
            &format!("etag: \"v1\"\r\ncontent-range: bytes {first}-{last}/{LONG}\r\n"),
            &all[first..=last],
        ),
        // The CRC-32 of all of it.
        None => Reply::new(200, "etag: \"v1\"\r\nx-amz-checksum-crc32: @\r\n", &all),
    };
    reply.head = reply.head.replace('@', CRC32);
    let cut = cut.unwrap_or(CUT);
    reply.cut = (cut < reply.body.len()).then_some(cut);
    reply
}

const CRC32: &str = "SPEc7g==";

/// A list that is none, or that has no end.
fn list(query: &str) -> Reply {
    let text = if query.contains("prefix=deep") {
        "<a>".repeat(100_000)
    } else if query.contains("prefix=cut") {
        "<ListBucketResult><Contents><Key>a</Key>".to_owned()
    } else if query.contains("prefix=page") {
        "<!doctype html><title>Welcome</title>".to_owned()
    } else if query.contains("prefix=large") {
        let mut reply = Reply::new(200, "", b"");
        reply.head = "HTTP/1.1 200 x\r\ncontent-length: 1000000000000\r\n\r\n".to_owned();
        return reply;
    } else {
        // The same page again and again.
        "<s:ListBucketResult xmlns:s=\"x\"><!-- <Contents/> --><Contents><Key><![CDATA[a&b]]></Key>\
         <Size>1</Size><LastModified>2026-01-01T00:00:00Z</LastModified></Contents><IsTruncated>true</IsTruncated>\
         <NextContinuationToken>again</NextContinuationToken></s:ListBucketResult>"
            .to_owned()
    };
    Reply::new(200, "content-type: application/xml\r\n", text.as_bytes())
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

/// The next request, or `None` at the end.
fn read(reader: &mut impl BufRead) -> Option<Request> {
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut words = first.split(' ');
    let method = words.next()?.to_owned();
    let path = words.next()?;
    let path = path.strip_prefix("/photos/").unwrap_or(path).to_owned();
    let mut headers = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if line.trim_end().is_empty() {
            break;
        }
        headers.push_str(&line);
    }
    let mut request = Request {
        method,
        path,
        headers,
        body: Vec::new(),
    };
    let length = request.header("content-length").unwrap_or("0");
    request.body = vec![0; length.trim().parse().ok()?];
    reader.read_exact(&mut request.body).ok()?;
    Some(request)
}
