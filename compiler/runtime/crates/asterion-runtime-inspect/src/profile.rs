//! Writes a profile in the format of pprof: the message `Profile` of `profile.proto` in the
//! encoding of Protocol Buffers, packed with gzip. `go tool pprof` and speedscope read it.
//!
//! The few parts of the encoding that a profile needs are here: a field is its number and its kind,
//! and then a whole number, or a length and as many bytes.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asterion_runtime_fibers::threads::BETWEEN_SAMPLES;
use asterion_runtime_objects::samples::EVERY;
use asterion_runtime_panics::failure;
use flate2::Compression;
use flate2::write::GzEncoder;

use crate::code;

/// What a profile measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Samples and nanoseconds of processor time, during this time.
    Processor { time: Duration },
    /// Objects that live and their bytes.
    Memory,
}

/// A step of the list of calls of a sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Step<'name> {
    /// The code of the program just before this address, as a call that comes back to it.
    Code(u64),
    /// What has a name and no address.
    Named(&'name str),
}

/// A message of Protocol Buffers while it is written.
#[derive(Debug, Default)]
struct Message(Vec<u8>);

impl Message {
    fn varint(&mut self, mut number: u64) {
        // Seven bits in each byte, the lowest first. The highest bit says that more come.
        loop {
            let [low, ..] = number.to_le_bytes();
            number >>= 7;
            if number == 0 {
                self.0.push(low & 0x7f);
                return;
            }
            self.0.push(low | 0x80);
        }
    }

    /// A field with a whole number.
    fn number(&mut self, field: u64, number: u64) {
        self.varint(field << 3);
        self.varint(number);
    }

    /// A field with bytes: text, a message, or a list of numbers.
    fn bytes(&mut self, field: u64, bytes: &[u8]) {
        self.varint(field << 3 | 2);
        self.varint(u64::try_from(bytes.len()).unwrap_or_default());
        self.0.extend_from_slice(bytes);
    }

    /// A field with a list of numbers.
    fn numbers(&mut self, field: u64, numbers: impl IntoIterator<Item = u64>) {
        let mut list = Message::default();
        for number in numbers {
            list.varint(number);
        }
        self.bytes(field, &list.0);
    }
}

/// Things of a kind that a profile has once and refers to by a number, in the order of these.
#[derive(Debug)]
struct Once<K>(BTreeMap<K, u64>);

impl<K: Ord> Once<K> {
    /// The number of a thing, counted from `first`, and whether it is new.
    fn number(&mut self, key: K, first: u64) -> (u64, bool) {
        let next = first + u64::try_from(self.0.len()).unwrap_or_default();
        let number = *self.0.entry(key).or_insert(next);
        (number, number == next)
    }
}

/// A profile while samples are added.
#[derive(Debug)]
pub(crate) struct Builder<'name> {
    kind: Kind,
    /// The fields that are written so far.
    written: Message,
    texts: Once<String>,
    /// The functions by their name and file.
    functions: Once<(u64, u64)>,
    locations: Once<Step<'name>>,
}

impl<'name> Builder<'name> {
    pub(crate) fn new(kind: Kind) -> Builder<'name> {
        let mut builder = Builder {
            kind,
            written: Message::default(),
            texts: Once(BTreeMap::new()),
            functions: Once(BTreeMap::new()),
            locations: Once(BTreeMap::new()),
        };
        // The first text is empty, as the format asks for.
        builder.text("");
        let values = match kind {
            Kind::Processor { .. } => [("samples", "count"), ("cpu", "nanoseconds")],
            Kind::Memory => [("inuse_objects", "count"), ("inuse_space", "bytes")],
        };
        for (name, unit) in values {
            let value = builder.value_type(name, unit);
            builder.written.bytes(1, &value.0);
        }
        builder
    }

    /// The number of a text.
    fn text(&mut self, text: &str) -> u64 {
        let (number, is_new) = self.texts.number(text.to_owned(), 0);
        if is_new {
            self.written.bytes(6, text.as_bytes());
        }
        number
    }

    /// What a number means: its name and unit.
    fn value_type(&mut self, name: &str, unit: &str) -> Message {
        let mut message = Message::default();
        message.number(1, self.text(name));
        message.number(2, self.text(unit));
        message
    }

    /// Adds a sample: its calls, the innermost first, and its two numbers.
    pub(crate) fn add(&mut self, steps: impl IntoIterator<Item = Step<'name>>, values: [u64; 2]) {
        let locations: Vec<u64> = steps.into_iter().map(|step| self.location(step)).collect();
        let mut sample = Message::default();
        sample.numbers(1, locations);
        sample.numbers(2, values);
        self.written.bytes(2, &sample.0);
    }

    /// The number of the location of a step.
    fn location(&mut self, step: Step<'name>) -> u64 {
        let (number, is_new) = self.locations.number(step, 1);
        if !is_new {
            return number;
        }
        let mut location = Message::default();
        location.number(1, number);
        let places = match step {
            Step::Code(after) => {
                location.number(3, after.saturating_sub(1));
                code::places(after)
            }
            Step::Named(_) => Vec::new(),
        };
        let name = match step {
            Step::Named(name) => name,
            Step::Code(_) => "code without a name",
        };
        if places.is_empty() {
            let line = self.line(name, "", 0);
            location.bytes(4, &line.0);
        }
        for place in places {
            let line = self.line(place.function, place.file, place.line);
            location.bytes(4, &line.0);
        }
        self.written.bytes(4, &location.0);
        number
    }

    /// A line of a function.
    fn line(&mut self, function: &str, file: &str, line: u32) -> Message {
        let (name, file) = (self.text(function), self.text(file));
        let (number, is_new) = self.functions.number((name, file), 1);
        if is_new {
            let mut function = Message::default();
            function.number(1, number);
            function.number(2, name);
            function.number(3, name);
            function.number(4, file);
            self.written.bytes(5, &function.0);
        }
        let mut message = Message::default();
        message.number(1, number);
        message.number(2, u64::from(line));
        message
    }

    /// The whole profile, packed.
    pub(crate) fn finish(mut self) -> Vec<u8> {
        let (period, every, time) = match self.kind {
            Kind::Processor { time } => {
                let every = BETWEEN_SAMPLES.subsec_nanos();
                (self.value_type("cpu", "nanoseconds"), every, time)
            }
            Kind::Memory => (self.value_type("space", "bytes"), EVERY, Duration::ZERO),
        };
        let nanos = |time: Duration| u64::try_from(time.as_nanos()).unwrap_or(u64::MAX);
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let start = nanos(now.unwrap_or_default()).saturating_sub(nanos(time));
        self.written.number(9, start);
        self.written.number(10, nanos(time));
        self.written.bytes(11, &period.0);
        self.written.number(12, u64::from(every));
        packed(&self.written.0).unwrap_or_else(|_| failure::panic("a profile could not be packed"))
    }
}

fn packed(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes)?;
    encoder.finish()
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::time::Duration;

    use flate2::read::GzDecoder;

    use super::{Builder, Kind, Message, Step};

    // [PRG-56]
    #[test]
    fn numbers_and_texts_are_written_as_protocol_buffers_are() {
        // The examples of the description of the encoding.
        let mut message = Message::default();
        message.number(1, 150);
        message.bytes(2, b"testing");
        message.numbers(6, [3, 270, 86942]);
        let mut expected = vec![0x08, 0x96, 0x01, 0x12, 0x07];
        expected.extend(b"testing");
        expected.extend([0x32, 0x06, 0x03, 0x8e, 0x02, 0x9e, 0xa7, 0x05]);
        assert_eq!(message.0, expected);
    }

    // [PRG-56], [PRG-57]
    #[test]
    fn a_step_is_written_once_and_named() {
        let kind = Kind::Processor {
            time: Duration::from_secs(1),
        };
        for kind in [kind, Kind::Memory] {
            let mut builder = Builder::new(kind);
            builder.add([Step::Named("inner"), Step::Named("outer")], [1, 2]);
            builder.add([Step::Named("outer")], [3, 4]);
            let mut bytes = Vec::new();
            let packed = builder.finish();
            GzDecoder::new(packed.as_slice())
                .read_to_end(&mut bytes)
                .unwrap();
            let count = |part: &[u8]| {
                bytes
                    .windows(part.len())
                    .filter(|found| *found == part)
                    .count()
            };
            assert_eq!((count(b"inner"), count(b"outer")), (1, 1));
            // The samples: the locations 1 and 2, and then 2 alone.
            assert_eq!(count(&[0x12, 8, 0x0a, 2, 1, 2, 0x12, 2, 1, 2]), 1);
            assert_eq!(count(&[0x12, 7, 0x0a, 1, 2, 0x12, 2, 3, 4]), 1);
        }
    }
}
