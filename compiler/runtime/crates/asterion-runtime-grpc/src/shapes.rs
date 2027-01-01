//! The values of `std/net/grpc` that the runtime library makes and reads. The order of fields and
//! variants is that of the modules in `stdlib/src/net/grpc/`.

use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_http::shared::{self, Problem, ServerKeys};
use asterion_runtime_io::handles::{self, Opened};
use asterion_runtime_io::notices::{self, Notices};
use asterion_runtime_objects::objects;
use asterion_runtime_values::{bytes, text, values};
use http::HeaderMap;

use crate::calls::Call;
use crate::calls::coming::Came;
use crate::headers;
use crate::server::Server;
use crate::status::Status;

/// How a server works.
pub(crate) struct Settings {
    /// How many connections are open at once, and how many calls.
    pub(crate) most: usize,
    /// How many calls are open at once on one connection.
    pub(crate) most_calls: usize,
    /// The most bytes of a message that is taken.
    pub(crate) most_bytes: usize,
    pub(crate) keys: Option<ServerKeys>,
    /// How long the calls that run may take to end when the program is asked to stop.
    pub(crate) ends_within: Duration,
    /// Where it says what goes on.
    pub(crate) notices: Arc<Notices>,
}

/// What an `Option` of an object holds.
fn inside_object(option: u64) -> Option<u64> {
    (option != 0).then_some(option)
}

/// What an `Option` of a number holds.
fn inside_number(option: u64) -> Option<u64> {
    (values::tag(option) == 0).then(|| objects::field(option, 0))
}

fn size(word: u64) -> usize {
    usize::try_from(word).unwrap_or(usize::MAX)
}

/// The `Settings` of a server, or why its keys cannot be used.
pub(crate) fn settings(settings: u64) -> Result<Settings, Problem> {
    let tls = inside_object(objects::field(settings, 3));
    let clients = objects::field(settings, 4);
    let notices = notices::of(objects::field(settings, 6));
    let keys = tls.map(|tls| ServerKeys::read(tls, clients, &notices));
    Ok(Settings {
        most: size(objects::field(settings, 0)),
        most_calls: size(objects::field(settings, 1)),
        most_bytes: size(objects::field(settings, 2)),
        keys: keys.transpose()?,
        ends_within: Duration::from_millis(objects::field(settings, 5)),
        notices,
    })
}

/// What a call of the client begins with.
pub(crate) struct Outgoing {
    pub(crate) url: String,
    /// The `Tls` of the client, which is only read before the call waits.
    pub(crate) keys: Option<u64>,
    /// The path of the roots that the certificate of the server has to lead to.
    pub(crate) roots: Option<String>,
    pub(crate) path: String,
    pub(crate) headers: Option<HeaderMap>,
    pub(crate) limit: Option<Duration>,
    pub(crate) most: usize,
}

/// The time in an `Option[i64]` of milliseconds.
fn time(option: u64) -> Option<Duration> {
    let millis = inside_number(option)?.cast_signed();
    Some(Duration::from_millis(u64::try_from(millis).unwrap_or(0)))
}

/// An `Outgoing`.
pub(crate) fn outgoing(outgoing: u64) -> Outgoing {
    Outgoing {
        url: text::string(objects::field(outgoing, 0)),
        keys: inside_object(objects::field(outgoing, 1)),
        path: text::string(objects::field(outgoing, 2)),
        headers: headers::of_call(objects::field(outgoing, 3)),
        limit: time(objects::field(outgoing, 4)),
        most: size(objects::field(outgoing, 5)),
        roots: inside_object(objects::field(outgoing, 6)).map(text::string),
    }
}

/// A `Server`.
pub(crate) fn server(server: Arc<Server>, address: &str) -> u64 {
    let Opened { number, held } = handles::opened(server);
    values::fields(0, &[number, text::new(address), held], 0b110)
}

/// A `Link`.
pub(crate) fn link(call: Call) -> u64 {
    let Opened { number, held } = handles::opened(Arc::new(call));
    values::fields(0, &[number, held], 0b10)
}

/// What a server knows of a call that came.
pub(crate) struct Arrived {
    pub(crate) path: String,
    pub(crate) headers: HeaderMap,
    pub(crate) limit: Option<Duration>,
    pub(crate) from: String,
    /// The name in the certificate of the client.
    pub(crate) client: Option<String>,
    /// Whether the messages of the answer are made smaller.
    pub(crate) is_small: bool,
}

/// An `Arrived` for a call.
pub(crate) fn arrived(call: Call, arrived: &Arrived) -> u64 {
    let limit = match arrived.limit {
        Some(limit) => {
            let millis = u64::try_from(limit.as_millis()).unwrap_or(u64::MAX >> 1);
            values::fields(0, &[millis], 0)
        }
        None => values::fields(1, &[], 0),
    };
    let client = match &arrived.client {
        Some(name) => text::some_object(text::new(name)),
        None => text::none(),
    };
    let made = [
        link(call),
        text::new(&arrived.path),
        shared::headers(&arrived.headers),
        limit,
        text::new(&arrived.from),
        client,
        u64::from(arrived.is_small),
    ];
    values::fields(0, &made, 0b011_1111)
}

/// A `Came`.
pub(crate) fn came(came: Came) -> u64 {
    match came {
        Came::Message(message) => {
            let made = [bytes::array(&message.bytes), u64::from(message.is_small)];
            values::fields(0, &made, 0b01)
        }
        Came::End(status) => {
            let made = [
                u64::from(status.code),
                text::new(&status.message),
                shared::headers(&status.trailers),
                u64::from(status.repeatable),
            ];
            values::fields(1, &made, 0b0110)
        }
    }
}

/// A `Status` as a failure of the program. Its code is one that is not 0.
pub(crate) fn failure(status: &Status) -> u64 {
    let code = u16::try_from(status.code.saturating_sub(1)).unwrap_or(1);
    let made = [
        values::fields(code, &[], 0),
        text::new(&status.message),
        values::object_array(&[]),
        shared::headers(&status.trailers),
        u64::from(status.repeatable),
        text::none(),
    ];
    values::fields(0, &made, 0b10_1111)
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;
    use asterion_runtime_values::{text, values};

    use super::{failure, outgoing};
    use crate::status::Status;

    // [PRG-75]
    #[test]
    fn a_call_comes_from_the_program_and_a_failure_goes_back() {
        let header = values::fields(0, &[text::new("x-a"), text::new("1")], 0b11);
        let made = [
            text::new("http://a:1"),
            text::none(),
            text::new("/a.B/C"),
            values::object_array(&[header]),
            values::fields(0, &[1500], 0),
            9,
            values::fields(0, &[text::new("roots.pem")], 0b1),
        ];
        let object = values::fields(0, &made, 0b101_1111);
        let read = outgoing(object);
        assert_eq!(
            (read.url.as_str(), read.path.as_str()),
            ("http://a:1", "/a.B/C")
        );
        assert_eq!(read.headers.map(|headers| headers.len()), Some(1));
        assert_eq!(read.limit.map(|limit| limit.as_millis()), Some(1500));
        assert_eq!((read.keys, read.most), (None, 9));
        assert_eq!(read.roots.as_deref(), Some("roots.pem"));
        objects::release(object);

        let failed = failure(&Status::new(5, "gone"));
        assert_eq!(values::tag(objects::field(failed, 0)), 4);
        assert_eq!(text::string(objects::field(failed, 1)), "gone");
        assert_eq!(objects::field(failed, 4), 0);
        assert_eq!(values::tag(objects::field(failed, 5)), 1);
        objects::release(failed);
    }
}
