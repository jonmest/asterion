//! The requests of the client, whose answers are read in parts (PRG-16, PRG-19). A request has
//! a connection for itself, which later ones use again: over TLS for `https`, with HTTP/2 if the server chose it during the
//! handshake, and with HTTP/1.1 otherwise.

use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_io::machine::clock::Moment;
use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::values;
use http_body_util::{BodyExt, Limited};
use hyper::body::{Body, Bytes, Incoming};
use hyper::header::{CONTENT_ENCODING, CONTENT_LENGTH, HeaderMap, SET_COOKIE, UPGRADE};
use hyper::upgrade;
use hyper::{Method, Response, StatusCode};
use tokio::sync::{mpsc, oneshot};
use tokio::time;

#[cfg(feature = "tls")]
use super::connections::making;
use super::connections::opening::{self, Connection, Leaving};
use super::decoding::{self, AnswerBody};
use super::limit::Limit;
use super::pool::{self, Origin, Wanted};
use super::proxies;
use super::redirects::{self, Asked, Sent};
use super::target::{Scheme, Target, target};
use super::tls::{self, Identity};
use crate::io::upgraded::{self, Carried};
use crate::problems::{About, HttpProblem};
use crate::shapes::{self, Call, Trust};
use crate::streams::{self, OfClient};
use crate::writers::{self, Client};

/// How much of the body of an answer that points elsewhere is read, so that its connection can be
/// kept. A longer body closes the connection.
const DRAINED: usize = 64 * 1024;

/// How long the body of an answer that points elsewhere may take to be read, so that a server
/// that never ends it cannot keep its connection and the task that reads it.
const DRAINED_WITHIN: Duration = Duration::from_secs(1);

/// A mark on an answer whose request asked for a body without an encoding. If it has one all the
/// same, the program gets it as it came, because that is how the server keeps it.
#[derive(Debug, Clone, Copy)]
struct AsItCame;

/// Sends a request, follows the answers that point elsewhere if it should, and waits for the head
/// of the last answer.
async fn exchange(
    mut asked: Asked,
    about: About,
    limit: Limit,
) -> Result<Response<Incoming>, HttpProblem> {
    let is_plain = asked.wants_no_encoding();
    for step in 0..=redirects::MOST {
        let answered = send_once(&mut asked).await;
        let mut response = if step > 0 && !about.repeatable {
            redirects::after_answer(answered)?
        } else {
            answered?
        };
        if is_plain {
            response.extensions_mut().insert(AsItCame);
        }
        match redirects::next(asked, &response)? {
            Some(next) => {
                drain(response, limit);
                asked = next;
            }
            None => return Ok(response),
        }
    }
    Err(HttpProblem::Other(format!(
        "it redirected to another address more than {} times",
        redirects::MOST
    )))
}

/// Sends a request on a kept connection to its origin if there is one, else on a new one. A
/// request that a kept connection did not send, that the server says it did not begin, or that can be sent again after
/// the connection broke, goes on a new connection.
async fn send_once(asked: &mut Asked) -> Result<Response<Incoming>, HttpProblem> {
    let origin = Origin::of(&asked.target);
    let mut request = asked.request()?;
    let oldest = if asked.can_repeat() {
        pool::IDLE_TIME
    } else {
        pool::FRESH
    };
    let begun = Moment::now();
    let mut wanted = Wanted {
        oldest,
        since: None,
    };
    // Whether the server may have done what a connection that broke carried to it.
    let mut was_sent = false;
    let mut tries = 0;
    loop {
        let mut connection = match connection(&origin, &asked.target, wanted).await {
            Err(HttpProblem::NotConnected(reason)) if was_sent => {
                let reason = format!("the other side closed it, and then: {reason}");
                return Err(HttpProblem::ConnectionLost(reason));
            }
            found => found?,
        };
        // One that is new did not close because nobody used it.
        let was_kept = connection.made < begun;
        asked.is_sent.store(true, Ordering::SeqCst);
        let unanswered = match connection.send(request).await {
            Ok(response) => return Ok(carried(origin, connection, response)),
            Err(unanswered) => unanswered,
        };
        // Whatever ended this connection may have ended those from before as well.
        wanted.since = Some(Moment::now());
        tries += 1;
        // One that others share can end because of them, also if it is new.
        if (was_kept || connection.is_shared() && tries < TRIES)
            && let Some(unsent) = unanswered.unsent
        {
            request = unsent;
            continue;
        }
        let is_untouched = unanswered.is_untouched;
        asked.is_sent.store(!is_untouched, Ordering::SeqCst);
        let is_lost = matches!(unanswered.problem, HttpProblem::ConnectionLost(_));
        // A server that is just being replaced takes a connection, and then no request on it.
        let goes_again = if is_untouched {
            asked.is_whole() && tries < TRIES
        } else {
            was_kept && is_lost && asked.can_repeat()
        };
        if !goes_again {
            return Err(unanswered.problem);
        }
        was_sent |= !is_untouched;
        request = asked.request()?;
    }
}

/// How many connections a request gets while the server says that it did not begin it.
const TRIES: usize = 3;

/// A kept connection for a request, or a new one.
async fn connection(
    origin: &Origin,
    target: &Target,
    wanted: Wanted,
) -> Result<Connection, HttpProblem> {
    #[cfg(feature = "tls")]
    if target.scheme == Scheme::Tls {
        return making::connection(origin, target, wanted).await;
    }
    match pool::take_ready(origin, wanted).await {
        Some(kept) => Ok(kept),
        None => opening::open(target).await,
    }
}

/// The answer that came on `connection`, with what closes the connection if the program does not read
/// the body to its end. The connection is kept once it did.
fn carried(
    origin: Origin,
    mut connection: Connection,
    mut response: Response<Incoming>,
) -> Response<Incoming> {
    connection.lasts = pool::lasts(response.headers());
    let leaving = pool::keep(origin, connection);
    response.extensions_mut().insert(leaving);
    response
}

/// Sends a request that asks to go on in another protocol, on a connection of its own. After the
/// answer 101, `parts` go to the connection, and what comes from it is in the answer.
async fn go_on(
    mut asked: Asked,
    parts: mpsc::Receiver<Bytes>,
) -> Result<Response<Incoming>, HttpProblem> {
    let request = asked.request()?;
    let mut connection = opening::open(&asked.target).await?;
    let answered = connection.send(request).await;
    let mut response = answered.map_err(|unanswered| unanswered.problem)?;
    if response.status() == StatusCode::SWITCHING_PROTOCOLS {
        let (work, came) = upgraded::carry(upgrade::on(&mut response), parts);
        response.extensions_mut().insert(Carried::new(came));
        reactor::begin(work);
    }
    Ok(response)
}

/// Reads the body of an answer that points elsewhere to its end on the threads of the reactor, so
/// that its connection can be kept. The body has at most the time of its request, and a short time
/// of its own so that a body that never ends closes the connection.
fn drain(response: Response<Incoming>, limit: Limit) {
    let leaving = response.extensions().get::<Leaving>().cloned();
    let body = Limited::new(response.into_body(), DRAINED);
    let within = limit
        .length()
        .map_or(DRAINED_WITHIN, |within| within.min(DRAINED_WITHIN));
    reactor::begin(async move {
        let is_whole = matches!(time::timeout(within, body.collect()).await, Ok(Ok(_)));
        match leaving {
            Some(leaving) if is_whole => leaving.is_read(),
            Some(leaving) => leaving.leave(),
            None => {}
        }
    });
}

/// Where a call goes, with the settings of TLS read before the request waits, if it needs them: reading the
/// root certificates the first time takes a few milliseconds of files.
fn prepared(call: &Call) -> Result<Target, HttpProblem> {
    let mut target = target(&call.url)?;
    if target.scheme == Scheme::Tls {
        target.identity = tls::identity(&call.trust)?;
        tls::config(target.identity.as_ref()).map(|_| ())?;
    }
    target.proxy = proxies::of(&target, call.proxy.as_deref())?;
    Ok(target)
}

/// The settings of TLS for another server than that of the call, which does not get to see the certificate.
fn elsewhere(call: &Call) -> Result<Option<Identity>, HttpProblem> {
    let trust = Trust {
        keys: None,
        roots: call.trust.roots.clone(),
    };
    if call.trust == Trust::default() {
        return Ok(None);
    }
    tls::identity(&trust)
}

/// The method of hyper for the name of a `Method`.
fn method(name: &str) -> Method {
    Method::from_bytes(name.as_bytes()).unwrap_or(Method::GET)
}

/// Gives back a failure without waiting.
fn fails(problem: &HttpProblem, about: &About) -> Pair {
    results::answer(Waited::Done(()), |()| problem.failure(about))
}

/// `Http.ask(call)`: sends a request, and waits for the status and headers of the answer.
#[must_use]
pub fn ask(call: u64) -> Pair {
    let mut call = shapes::call(call);
    let limit = call.limit;
    let mut about = About::call(&call);
    let prepared = prepared(&call).and_then(|target| Ok((target, elsewhere(&call)?)));
    let (target, elsewhere) = match prepared {
        Ok(prepared) => prepared,
        Err(problem) => return fails(&problem, &about),
    };
    let body = mem::take(&mut call.body);
    let without = matches!(call.method, "GET" | "HEAD") || body.is_empty();
    let is_sent = Arc::new(AtomicBool::new(false));
    let asked = Asked {
        url: call.url,
        target,
        method: method(call.method),
        headers: call.headers,
        body: Sent::Whole((!without).then(|| Bytes::from(body))),
        follows: call.follows_redirects,
        elsewhere,
        proxy: call.proxy,
        is_sent: Arc::clone(&is_sent),
    };
    let of_exchange = about.clone();
    let waited = reactor::wait(Work::Answer, async move {
        limit
            .of(Box::pin(exchange(asked, of_exchange, limit)))
            .await
    });
    results::answer(waited, |answered| match answered {
        Ok(response) => stream_of(response, about, limit),
        Err(problem) => {
            // Without a connection in time, the server got nothing.
            about.repeatable |= !is_sent.load(Ordering::SeqCst);
            problem.failure(&about)
        }
    })
}

/// `Http.begin_call(call)`: sends the head of a request, whose body a writer writes.
#[must_use]
pub fn begin(call: u64) -> Pair {
    let call = shapes::call(call);
    let limit = call.limit;
    let about = About::call(&call);
    let mut named = call.headers.iter();
    let goes_on = named.any(|header| header.is_named(UPGRADE.as_str()));
    let checked = match call.method {
        "GET" | "HEAD" if !goes_on => Err(HttpProblem::Other(format!(
            "a {} request has no body",
            call.method
        ))),
        _ => prepared(&call).and_then(|target| Ok((target, elsewhere(&call)?))),
    };
    let (mut target, elsewhere) = match checked {
        Ok(target) => target,
        Err(problem) => return fails(&problem, &about),
    };
    target.goes_on = goes_on;
    let of_request = about.clone();
    let (body, parts, writer) = if goes_on {
        let (parts, writer) = writers::for_connection(about);
        (Sent::Whole(None), Some(parts), writer)
    } else {
        let (body, writer) = writers::for_client(about);
        (Sent::Parts(Some(body)), None, writer)
    };
    let failure = Arc::new(Mutex::new(None));
    let failed = Arc::clone(&failure);
    let (answer, reply) = oneshot::channel();
    let asked = Asked {
        url: call.url,
        target,
        method: method(call.method),
        headers: call.headers,
        body,
        follows: call.follows_redirects,
        elsewhere,
        proxy: call.proxy,
        is_sent: Arc::default(),
    };
    let sending = reactor::begin_for(async move {
        let answered = match parts {
            Some(parts) => go_on(asked, parts).await,
            None => exchange(asked, of_request, limit).await,
        };
        if let Err(problem) = &answered {
            *failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(problem.clone());
        }
        drop(answer.send(answered));
    });
    let client = Client {
        failure,
        reply: Some(reply),
        abort: sending.stopper(),
        limit,
        goes_on,
    };
    let writer = writers::keep_client(writer, client, limit.length());
    results::answer(Waited::Done(()), |()| results::ok_object(writer))
}

/// The headers of an answer as `fetch` gives them: sorted by name, and the values of a name
/// joined with `, `, except for `set-cookie`. Names in `without` are left out. The objects are made
/// straight from the map, without Rust strings for the common single value.
fn fetched_headers(map: &HeaderMap, without: &[&str]) -> u64 {
    let mut sorted: Vec<(&str, &[u8])> = map
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_bytes()))
        .filter(|(name, _)| !without.iter().any(|one| name.eq_ignore_ascii_case(one)))
        .collect();
    sorted.sort_by(|left, right| left.0.cmp(right.0));
    let mut made: Vec<u64> = Vec::with_capacity(sorted.len());
    let mut at = 0;
    while let Some((name, _)) = sorted.get(at) {
        let is_cookie = name.eq_ignore_ascii_case(SET_COOKIE.as_str());
        let mut end = at.saturating_add(1);
        if !is_cookie {
            while sorted.get(end).is_some_and(|(next, _)| next == name) {
                end = end.saturating_add(1);
            }
        }
        let parts = sorted.get(at..end).unwrap_or_default();
        let header = match parts {
            [(_, one)] => shapes::header(name, one),
            _ => {
                let mut joined = String::new();
                for (place, (_, one)) in parts.iter().enumerate() {
                    if place > 0 {
                        joined.push_str(", ");
                    }
                    joined.push_str(&String::from_utf8_lossy(one));
                }
                shapes::header(name, joined.as_bytes())
            }
        };
        made.push(header);
        at = end;
    }
    values::object_array(&made)
}

/// Keeps the answer as an open stream, and gives it back, or a failure if the client does
/// not decode so many encodings.
pub(crate) fn stream_of(response: Response<Incoming>, about: About, limit: Limit) -> u64 {
    let encodings = if response.extensions().get::<AsItCame>().is_some() {
        Vec::new()
    } else {
        match decoding::encodings_of(&response) {
            Ok(encodings) => encodings,
            Err(problem) => return problem.failure(&about),
        }
    };
    let status = response.status().as_u16();
    // A decoded body has no length or encoding any more as it was on the way.
    let gone = [CONTENT_ENCODING.as_str(), CONTENT_LENGTH.as_str()];
    let without: &[&str] = if !encodings.is_empty() && !response.body().is_end_stream() {
        &gone
    } else {
        &[]
    };
    let headers = fetched_headers(response.headers(), without);
    let carried = response.extensions().get::<Carried>();
    if let Some(came) = carried.and_then(Carried::take) {
        let opened = streams::of_client_connection(about, came);
        return results::ok_object(shapes::incoming(opened, status, headers));
    }
    let of = OfClient {
        leaving: response.extensions().get().cloned(),
        limit,
    };
    let body = AnswerBody::new(response.into_body(), encodings);
    let opened = streams::of_answer(about, body, of);
    results::ok_object(shapes::incoming(opened, status, headers))
}

#[cfg(test)]
mod tests {
    use std::io::{ErrorKind, Read, Write};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    use asterion_runtime_io::reactor;
    use hyper::Method;

    use super::super::limit::Limit;
    use super::super::redirects::{Asked, Sent};
    use super::super::target::target;
    use super::exchange;
    use crate::problems::About;

    /// How many requests with a stalled answer that points elsewhere are made.
    const REQUESTS: usize = 32;

    /// Whether each `/start` connection was closed by the client.
    type Stalled = Arc<Mutex<Vec<Arc<AtomicBool>>>>;

    /// A server that answers `/start` with a redirect whose body never comes, and `/done` with an
    /// empty answer.
    struct Server {
        address: SocketAddr,
        stop: Arc<AtomicBool>,
        stalled: Stalled,
        worker: Option<JoinHandle<()>>,
    }

    impl Server {
        fn start() -> Server {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let address = listener.local_addr().unwrap();
            let stop = Arc::new(AtomicBool::new(false));
            let stalled = Arc::new(Mutex::new(Vec::new()));
            let server_stop = Arc::clone(&stop);
            let server_stalled = Arc::clone(&stalled);
            let worker = thread::spawn(move || {
                while !server_stop.load(Ordering::SeqCst) {
                    accept(&listener, &server_stalled);
                }
            });
            Server {
                address,
                stop,
                stalled,
                worker: Some(worker),
            }
        }

        fn url(&self, path: &str) -> String {
            format!("http://{}{path}", self.address)
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(worker) = self.worker.take() {
                drop(worker.join());
            }
        }
    }

    fn accept(listener: &TcpListener, stalled: &Stalled) {
        match listener.accept() {
            Ok((stream, _)) => {
                let flags = Arc::clone(stalled);
                thread::spawn(move || serve(stream, &flags));
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(1));
            }
            Err(_) => {}
        }
    }

    fn serve(mut stream: TcpStream, stalled: &Mutex<Vec<Arc<AtomicBool>>>) {
        drop(stream.set_read_timeout(Some(Duration::from_secs(10))));
        let mut head = Vec::new();
        let mut buffer = [0u8; 1024];
        while !head.ends_with(b"\r\n\r\n") {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(count) => head.extend_from_slice(&buffer[..count]),
            }
        }
        let text = String::from_utf8_lossy(&head);
        let path = text
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1));
        if path != Some("/start") {
            drop(
                stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                ),
            );
            drop(stream.flush());
            return;
        }
        let closed = Arc::new(AtomicBool::new(false));
        stalled.lock().unwrap().push(Arc::clone(&closed));
        let answer = b"HTTP/1.1 302 Found\r\nLocation: /done\r\nContent-Length: 1\r\n\r\n";
        if stream.write_all(answer).is_err() || stream.flush().is_err() {
            return;
        }
        loop {
            match stream.read(&mut buffer) {
                Ok(0) => {
                    closed.store(true, Ordering::SeqCst);
                    return;
                }
                Ok(_) => {}
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    return;
                }
                Err(_) => {
                    closed.store(true, Ordering::SeqCst);
                    return;
                }
            }
        }
    }

    fn all_closed(stalled: &Mutex<Vec<Arc<AtomicBool>>>, within: Duration) -> bool {
        let started = Instant::now();
        loop {
            {
                let flags = stalled.lock().unwrap();
                if flags.len() == REQUESTS && flags.iter().all(|flag| flag.load(Ordering::SeqCst)) {
                    return true;
                }
            }
            if started.elapsed() >= within {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    // [PRG-16]
    #[test]
    fn the_headers_of_an_answer_are_sorted_joined_and_made_once() {
        use asterion_runtime_objects::objects;
        use asterion_runtime_values::{arrays, text};
        use hyper::header::{HeaderMap, HeaderValue};

        use super::fetched_headers;

        let mut map = HeaderMap::new();
        map.append("x-b", HeaderValue::from_static("2"));
        map.append("set-cookie", HeaderValue::from_static("a=1"));
        map.append("set-cookie", HeaderValue::from_static("b=2"));
        map.append("x-a", HeaderValue::from_static("1"));
        map.append("x-a", HeaderValue::from_static("2"));
        map.append("content-length", HeaderValue::from_static("3"));
        let array = fetched_headers(&map, &["content-length"]);
        let length = arrays::length(array);
        let pairs: Vec<(String, String)> = (0..length)
            .map(|position| {
                let header = arrays::element(array, position);
                (
                    text::string(objects::field(header, 0)),
                    text::string(objects::field(header, 1)),
                )
            })
            .collect();
        assert_eq!(
            pairs,
            [
                ("set-cookie".to_owned(), "a=1".to_owned()),
                ("set-cookie".to_owned(), "b=2".to_owned()),
                ("x-a".to_owned(), "1, 2".to_owned()),
                ("x-b".to_owned(), "2".to_owned()),
            ]
        );
        objects::release(array);
    }

    // [PRG-16]
    #[test]
    fn a_stalled_body_after_a_redirect_does_not_keep_its_connection() {
        let server = Server::start();
        let url = server.url("/start");
        reactor::tokio().block_on(async {
            for _ in 0..REQUESTS {
                let target = target(&url).unwrap();
                let asked = Asked {
                    url: url.clone(),
                    target,
                    method: Method::GET,
                    headers: Vec::new(),
                    body: Sent::Whole(None),
                    follows: true,
                    elsewhere: None,
                    proxy: None,
                    is_sent: Arc::new(AtomicBool::new(false)),
                };
                let about = About {
                    url: Arc::from(asked.url.as_str()),
                    repeatable: true,
                };
                let limit = Limit::Whole(Duration::from_secs(30), Instant::now());
                let response = exchange(asked, about, limit).await.unwrap();
                assert_eq!(response.status().as_u16(), 200);
                drop(response);
            }
        });
        assert!(
            all_closed(&server.stalled, Duration::from_secs(5)),
            "the connections of the stalled redirect bodies stayed open"
        );
    }
}
