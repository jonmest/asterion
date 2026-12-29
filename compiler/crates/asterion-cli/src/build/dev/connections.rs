//! The connections of `asterion dev` whose request has not come whole yet (PKG-22). None of them
//! makes the others wait: each is read as far as it came, and answered once it is whole.

use std::io::{ErrorKind, Read};
use std::mem;
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use crate::build::dev::command::{self, Behind, Server};
use crate::build::dev::files::{self, Answer};
use crate::build::dev::proxy::Forwarded;
use crate::build::dev::request::{self, Request};

/// How many turns a connection may wait for its request: about half a minute. A browser opens
/// connections before it needs them.
const PATIENCE: u32 = 3000;

/// How many connections may wait at once. The oldest one is closed for a new one.
const MOST: usize = 128;

/// How long writing an answer may take.
const WRITING: Duration = Duration::from_secs(5);

/// A connection, and what came on it so far.
pub(crate) struct Waiting {
    stream: TcpStream,
    bytes: Vec<u8>,
    /// For how many turns it has waited.
    turns: u32,
}

/// Takes the new connections.
pub(crate) fn accept(listener: &TcpListener, waiting: &mut Vec<Waiting>) {
    while let Ok((stream, _)) = listener.accept() {
        if stream.set_nonblocking(true).is_err() {
            continue;
        }
        if waiting.len() >= MOST {
            waiting.remove(0);
        }
        waiting.push(Waiting {
            stream,
            bytes: Vec::new(),
            turns: 0,
        });
    }
}

/// Reads what came, and answers each request that came whole.
pub(crate) fn answer(waiting: &mut Vec<Waiting>, server: &mut Server) {
    let mut still = Vec::with_capacity(waiting.len());
    for mut connection in waiting.drain(..) {
        let state = read_more(&mut connection);
        match request::read(&connection.bytes) {
            request::Read::Partial if state == State::Open && connection.turns < PATIENCE => {
                connection.turns = connection.turns.saturating_add(1);
                still.push(connection);
            }
            request::Read::Partial => {}
            request::Read::Bad => {
                let response = files::status("400 Bad Request", "this is not a request");
                command::send(connection.stream, &response);
            }
            request::Read::Whole(request) => respond(connection.stream, &request, server),
        }
    }
    *waiting = still;
}

/// Whether more can come on a connection.
#[derive(PartialEq, Eq)]
enum State {
    Open,
    Closed,
}

/// Reads what came on `connection`.
fn read_more(connection: &mut Waiting) -> State {
    let mut buffer = [0_u8; 16 * 1024];
    loop {
        match connection.stream.read(&mut buffer) {
            Ok(0) => return State::Closed,
            Ok(count) => connection
                .bytes
                .extend_from_slice(buffer.get(..count).unwrap_or_default()),
            Err(error) if error.kind() == ErrorKind::WouldBlock => return State::Open,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return State::Closed,
        }
    }
}

/// Answers `request`.
fn respond(stream: TcpStream, request: &Request, server: &mut Server) {
    let is_ready =
        stream.set_nonblocking(false).is_ok() && stream.set_write_timeout(Some(WRITING)).is_ok();
    if !is_ready {
        return;
    }
    match files::answer(request, &server.folder, command::api_of(server)) {
        Answer::Response(response) => command::send(stream, &response),
        Answer::Events => server.pages.add(stream, &request.target, &server.outcome),
        Answer::Forward => match &server.behind {
            Behind::Api(api) => {
                let forwarded = api.forward(request, stream);
                server.forwarded.extend(forwarded);
            }
            Behind::Down => {
                let why = "the service does not run: the terminal of `asterion dev` says why";
                command::send(stream, &files::status("502 Bad Gateway", why));
            }
            Behind::Nobody => {
                let missing = files::status("404 Not Found", "there is no file here");
                command::send(stream, &missing);
            }
        },
    }
}

/// Passes on what the server of `--api` or the service sent since the last turn.
pub(crate) fn pass_on(server: &mut Server) {
    let forwarded = mem::take(&mut server.forwarded);
    server.forwarded = forwarded.into_iter().filter_map(Forwarded::turn).collect();
}
