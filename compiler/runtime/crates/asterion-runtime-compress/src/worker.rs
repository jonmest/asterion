//! What `std/encoding/compress` calls (PRG-73): an encoder or a decoder as a value of the program, which takes
//! bytes and gives others. It changes, so the library never lets a program see it.

use std::fmt::{self, Display, Formatter};
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_abi::{COUNT, Kind, MASK, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_panics::failure;
use asterion_runtime_values::{bytes, text};

use crate::decoding::{Decoder, Encoding};
use crate::encoding::{Encoder, Level};

/// The first word of such a value, which no other value of the runtime library has.
const WORKER: u64 = 202;

/// The most bytes that a decoder gives at once.
const MOST: usize = 64 * 1024;

/// An encoder or a decoder.
enum Work {
    Pack(Encoder),
    Unpack(Decoder, Start),
    /// It met broken bytes, for this reason.
    Broken(String),
}

/// The first bytes that a decoder got.
struct Start {
    encoding: Encoding,
    bytes: Vec<u8>,
}

impl Start {
    /// Keeps what is needed of the next bytes.
    fn note(&mut self, part: &[u8]) {
        let missing = 4_usize.saturating_sub(self.bytes.len());
        self.bytes.extend(part.iter().take(missing));
    }

    /// Why the bytes are broken, if the decoder says `problem`. It says that the end is missing also for a short text
    /// that has nothing to do with the encoding, and nothing useful about brotli.
    fn reason(&self, problem: Problem) -> Problem {
        let begins = |expected: &[u8]| expected.iter().zip(&self.bytes).all(|(a, b)| a == b);
        match (self.encoding, problem) {
            (Encoding::Gzip, Problem::Cut) if !begins(&[0x1f, 0x8b]) => Problem::Other("gzip"),
            // A part that decoders leave out begins in another way.
            (Encoding::Zstd, Problem::Cut)
                if !begins(&[0x28, 0xb5, 0x2f, 0xfd])
                    && self
                        .bytes
                        .get(1..)
                        .is_some_and(|rest| !rest.starts_with(&[0x2a])) =>
            {
                Problem::Other("zstd")
            }
            (Encoding::Brotli, Problem::Wrong(_)) => Problem::Brotli,
            (_, problem) => problem,
        }
    }
}

/// Why bytes cannot be unpacked.
enum Problem {
    /// They are something else than this.
    Other(&'static str),
    /// They are not brotli, or their end is missing. The decoder does not say which.
    Brotli,
    /// Other bytes come after the end.
    Rest,
    /// The end is missing.
    Cut,
    /// What the decoder says.
    Wrong(io::Error),
}

impl Display for Problem {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Other(name) => write!(formatter, "they do not start as {name} always does"),
            Problem::Brotli => {
                formatter.write_str("a part of them is wrong, or the end is missing")
            }
            Problem::Rest => formatter.write_str("there are other bytes after the end"),
            Problem::Cut => formatter.write_str("they end too early"),
            Problem::Wrong(error) => Display::fmt(error, formatter),
        }
    }
}

/// The encoding with this name.
fn encoding(name: u64) -> Encoding {
    match text::bytes(name) {
        b"gzip" => Encoding::Gzip,
        b"zlib" => Encoding::Zlib,
        b"deflate" => Encoding::Deflate,
        b"brotli" => Encoding::Brotli,
        b"zstd" => Encoding::Zstd,
        _ => failure::panic("there is no encoding with this name"),
    }
}

/// A new encoder if `packs` is not zero, or else a decoder. `level` is 0, 1, or 2.
#[must_use]
pub fn start(name: u64, packs: u64, level: u64) -> u64 {
    let encoding = encoding(name);
    let work = if packs == 0 {
        let start = Start {
            encoding,
            bytes: Vec::new(),
        };
        Work::Unpack(Decoder::new(vec![encoding]), start)
    } else {
        let level = match level {
            0 => Level::Fast,
            1 => Level::Usual,
            _ => Level::Small,
        };
        Work::Pack(Encoder::new(encoding, level))
    };
    let object = objects::allocate(40);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Native,
        tag: 0,
        fields: 2,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    memory::write(object, objects::field_offset(0), WORKER);
    let held = memory::arc_word(Arc::new(Mutex::new(work)));
    memory::write(object, objects::field_offset(1), held);
    object
}

/// The work that a value of the program stands for.
fn held(worker: u64) -> Arc<Mutex<Work>> {
    memory::arc_clone(objects::field(worker, 1))
}

/// The work, for this thread alone.
fn locked(work: &Mutex<Work>) -> MutexGuard<'_, Work> {
    work.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Gives it more bytes, which are the last ones if `last` is not zero. Gives whether it can go on.
#[must_use]
pub fn add(worker: u64, part: u64, last: u64) -> bool {
    let held = held(worker);
    let mut work = locked(&held);
    let part = bytes::to_vec(part);
    let added = match &mut *work {
        Work::Pack(encoder) => {
            let added = encoder.add(&part);
            if last == 0 {
                added
            } else {
                added.and_then(|()| encoder.finish())
            }
        }
        Work::Unpack(decoder, start) => {
            start.note(&part);
            decoder.feed(&part);
            if last != 0 {
                decoder.finish();
            }
            Ok(())
        }
        Work::Broken(_) => return false,
    };
    match added {
        Ok(()) => true,
        Err(error) => {
            *work = Work::Broken(error.to_string());
            false
        }
    }
}

/// What it made, as `Some` with an array, which is empty when more bytes must come first or the end
/// was reached. `None` if the bytes are broken.
#[must_use]
pub fn take(worker: u64) -> u64 {
    let held = held(worker);
    let mut work = locked(&held);
    let made = match &mut *work {
        Work::Pack(encoder) => Ok(encoder.take()),
        Work::Unpack(decoder, start) => unpacked(decoder).map_err(|problem| start.reason(problem)),
        Work::Broken(_) => return text::none(),
    };
    match made {
        Ok(made) => text::some_object(bytes::array(&made)),
        Err(problem) => {
            *work = Work::Broken(problem.to_string());
            text::none()
        }
    }
}

/// The next bytes of a decoder, or why there are none.
fn unpacked(decoder: &mut Decoder) -> Result<Vec<u8>, Problem> {
    let mut made = vec![0; MOST];
    match decoder.read(&mut made) {
        Ok(0) if decoder.has_rest() => Err(Problem::Rest),
        Ok(count) => {
            made.truncate(count);
            Ok(made)
        }
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(Vec::new()),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Err(Problem::Cut),
        Err(error) => Err(Problem::Wrong(error)),
    }
}

/// Why the bytes are broken, as text.
#[must_use]
pub fn problem(worker: u64) -> u64 {
    let held = held(worker);
    match &*locked(&held) {
        Work::Broken(problem) => text::new(problem),
        Work::Pack(_) | Work::Unpack(..) => text::new(""),
    }
}

/// The CRC-32 of bytes that come after others with the CRC-32 `before`.
#[must_use]
pub fn crc32(before: u64, part: u64) -> u64 {
    let before = u32::try_from(before & 0xffff_ffff).unwrap_or(0);
    let mut hasher = crc32fast::Hasher::new_with_initial(before);
    hasher.update(&bytes::to_vec(part));
    u64::from(hasher.finalize())
}

/// Lets go of a value whose last reference went. It is `false` for another value.
#[must_use]
pub fn freed(object: u64) -> bool {
    if objects::field(object, 0) != WORKER {
        return false;
    }
    drop(memory::arc_take::<Mutex<Work>>(objects::field(object, 1)));
    true
}
