//! Why a certificate is refused, also if the answer of the server is there before the client looks for it.
//!
//! `librdkafka` sends the first message of TLS and looks for the answer. Usually there is none yet. But a
//! thread that has to wait for its turn between the two finds all of it, and the connection ends in
//! another place. So that this happens at each run, and not only on a busy machine, `write` waits here
//! after such a message. The test is linked with the libraries in C, which use this one.

use std::ffi::{c_int, c_void};
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use std::{slice, thread};

use super::common;
use crate::client::Client;
use crate::problems::Problem;
use crate::settings::{Login, Settings};

/// Signed by nobody whom a machine trusts.
const STRANGER: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../crates/asterion-cli/tests/it/files/conformance/certificates/stranger.pem"
));

/// How long the answer of the server has, and how many messages waited for it.
const WAIT: Duration = Duration::from_millis(200);
static WAITED: AtomicUsize = AtomicUsize::new(0);

/// The first bytes of what begins a connection over TLS.
const HANDSHAKE: [u8; 2] = [22, 3];

unsafe extern "C" {
    fn writev(file: c_int, parts: *const Part, count: c_int) -> isize;
}

/// The bytes that `writev` writes.
#[repr(C)]
struct Part {
    bytes: *const c_void,
    length: usize,
}

/// What the libraries in C call to write: as always, but for the wait.
///
/// # Safety
/// `bytes` points to so many bytes, as for `write` of the system.
#[unsafe(no_mangle)]
unsafe extern "C" fn write(file: c_int, bytes: *const c_void, length: usize) -> isize {
    let part = Part { bytes, length };
    // SAFETY: the caller promises that the bytes are there.
    let written = unsafe { writev(file, &raw const part, 1) };
    if length > HANDSHAKE.len() {
        // SAFETY: as above, and there are more than these.
        let first = unsafe { slice::from_raw_parts(bytes.cast::<u8>(), HANDSHAKE.len()) };
        if first == HANDSHAKE {
            WAITED.fetch_add(1, Ordering::SeqCst);
            thread::sleep(WAIT);
        }
    }
    written
}

/// The bytes in the format PEM, which are base64 between two lines.
fn decoded(pem: &str) -> Vec<u8> {
    let signs = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let lines = pem.lines().filter(|line| !line.starts_with('-'));
    let values = lines.flat_map(str::bytes).filter_map(|sign| {
        let value = signs.iter().position(|one| *one == sign)?;
        u32::try_from(value).ok()
    });
    let values: Vec<u32> = values.collect();
    let mut bytes = Vec::new();
    for part in values.chunks(4) {
        let word = (0..4).fold(0, |word, at| word << 6 | part.get(at).copied().unwrap_or(0));
        bytes.extend(word.to_be_bytes().into_iter().skip(1).take(part.len() - 1));
    }
    bytes
}

/// Bytes with their length in three bytes before them.
fn sized(bytes: &[u8]) -> Vec<u8> {
    let length = u32::try_from(bytes.len()).unwrap_or(u32::MAX).to_be_bytes();
    length
        .into_iter()
        .skip(1)
        .chain(bytes.iter().copied())
        .collect()
}

/// What a server answers: that it speaks TLS 1.2, and its certificate. The client looks at that before
/// anything else.
fn answer(certificate: &[u8]) -> Vec<u8> {
    let mut hello = vec![3, 3];
    hello.extend([7; 32]);
    // No session; elliptic curves for the keys and the signature; no compression; and that it knows renegotiation.
    hello.extend([0, 0xc0, 0x2b, 0, 0, 5, 0xff, 1, 0, 1, 0]);
    let mut records = Vec::new();
    for (kind, body) in [(2, hello), (11, sized(&sized(certificate)))] {
        let message: Vec<u8> = [kind].into_iter().chain(sized(&body)).collect();
        let length = u16::try_from(message.len()).unwrap_or(u16::MAX);
        records.extend([22, 3, 3]);
        records.extend(length.to_be_bytes());
        records.extend(message);
    }
    records
}

// [PRG-133]
#[test]
fn an_answer_that_comes_at_once_is_refused_with_the_same_reason() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let answer = answer(&decoded(STRANGER));
        for connection in listener.incoming() {
            let mut connection = connection.unwrap();
            let mut asked = [0; 4096];
            // The client can have gone.
            drop(connection.read(&mut asked));
            drop(connection.write_all(&answer));
            drop(connection.read(&mut asked));
        }
    });
    common::run(async {
        let servers = format!("localhost:{port}");
        let settings = Settings::new(&servers, Login::Nobody, Duration::from_secs(5))?;
        let connected = Client::open(settings, Arc::default()).await.map(|_| ());
        let Err(Problem::NotConnected(problem)) = connected else {
            panic!("{connected:?}");
        };
        assert!(
            problem.contains("its certificate is not signed by anybody that this machine trusts"),
            "{problem}"
        );
        Ok(())
    });
    assert!(WAITED.load(Ordering::SeqCst) > 0, "no answer came at once");
}
