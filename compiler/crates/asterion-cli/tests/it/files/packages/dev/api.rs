//! `asterion dev --api` passes on what no file answers (PKG-22).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::thread;

use crate::files::packages::dev::helpers::{self, DEADLINE};

/// Reads a request with its body, whose length it gives.
fn read_request(stream: &mut TcpStream) -> String {
    let mut request = Vec::new();
    let mut buffer = [0; 1024];
    loop {
        let text = String::from_utf8_lossy(&request).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "));
            let length: usize = length.map_or(0, |length| length.parse().unwrap());
            if body.len() >= length {
                return text;
            }
        }
        let count = stream.read(&mut buffer).unwrap();
        assert!(count > 0, "the request ended early");
        request.extend_from_slice(&buffer[..count]);
    }
}

/// Plays a server that answers `count` requests with `made`, and gives the requests it got.
fn server(count: usize) -> (u16, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = thread::spawn(move || {
        let mut requests = Vec::new();
        for _ in 0..count {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(DEADLINE)).unwrap();
            let request = read_request(&mut stream);
            stream
                .write_all(b"HTTP/1.1 201 Created\r\ncontent-length: 4\r\n\r\nmade")
                .unwrap();
            requests.push(request);
        }
        requests
    });
    (port, served)
}

// [PKG-22]
#[test]
fn what_no_file_answers_goes_to_the_api() {
    let (api_port, served) = server(2);
    let folder = helpers::package("api");
    let api = format!("http://127.0.0.1:{api_port}/base/");
    let dev = helpers::start(&folder, &["--api", &api]);
    let posted = helpers::ask(
        dev.port,
        "POST /notes?all HTTP/1.1\r\nhost: here\r\nconnection: keep-alive\r\n\
         content-type: text/plain\r\ncontent-length: 2\r\n\r\nhi",
    );
    assert_eq!(posted.status, "HTTP/1.1 201 Created");
    assert_eq!(posted.body, "made");
    assert_eq!(helpers::get(dev.port, "/notes/1").body, "made");
    // A file is still served from the folder.
    assert_eq!(
        helpers::get(dev.port, "/dist/main.js").status,
        "HTTP/1.1 200 OK"
    );

    let requests = served.join().unwrap();
    assert_eq!(
        requests[0],
        format!(
            "POST /base/notes?all HTTP/1.1\r\ncontent-type: text/plain\r\ncontent-length: 2\r\n\
             host: 127.0.0.1:{api_port}\r\nconnection: close\r\n\r\nhi"
        )
    );
    assert!(
        requests[1].starts_with("GET /base/notes/1 HTTP/1.1\r\n"),
        "{}",
        requests[1]
    );
}

// [PKG-22]
#[test]
fn an_api_that_cannot_be_reached_or_read_is_said() {
    let folder = helpers::package("api_gone");
    let api = format!("http://127.0.0.1:{}", helpers::free_port());
    let dev = helpers::start(&folder, &["--api", &api]);
    let answer = helpers::get(dev.port, "/notes");
    assert_eq!(answer.status, "HTTP/1.1 502 Bad Gateway");
    assert!(
        answer
            .body
            .starts_with("the server of `--api` at 127.0.0.1:"),
        "{}",
        answer.body
    );
    drop(dev);

    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args([
            "dev",
            folder.to_str().unwrap(),
            "--api",
            "https://example.com",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "`--api https://example.com` is not a URL that starts with `http://`, such as \
         `http://127.0.0.1:8082`\n"
    );
}
