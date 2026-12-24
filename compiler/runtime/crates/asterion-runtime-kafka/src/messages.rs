//! The messages of `std/net/kafka`, as Rust values and as objects of the program.

use std::sync::Arc;

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_values::{arrays, bytes, text, values};
use rdkafka::message::{self, BorrowedMessage, Message as _, OwnedHeaders};

use crate::member::Partition;
use crate::native;
use crate::notices::{Level, Notice};

/// A message to send.
pub(crate) struct Record {
    pub(crate) topic: String,
    pub(crate) key: Option<Vec<u8>>,
    pub(crate) value: Option<Vec<u8>>,
    pub(crate) headers: Vec<Header>,
}

/// A message that came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Received {
    pub(crate) place: Place,
    /// The microseconds since 1970, as a `Time` counts them. Kafka has milliseconds.
    time: i64,
    key: Option<Vec<u8>>,
    pub(crate) value: Option<Vec<u8>>,
    pub(crate) headers: Vec<Header>,
}

/// A name and a value that go with a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Header {
    pub(crate) name: String,
    pub(crate) value: Vec<u8>,
}

/// The place of a message: a topic, one of its partitions, and the number of the message there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) topic: Arc<str>,
    pub(crate) partition: i32,
    pub(crate) offset: i64,
}

/// The variant of an object.
pub(crate) fn tag(object: u64) -> u16 {
    Shape::from_word(memory::read(object, SHAPE)).map_or(0, |shape| shape.tag)
}

/// The notice in a `Notice` of the program.
pub(crate) fn notice(notice: u64) -> Notice {
    let part = |position| text::string(objects::field(notice, position));
    let level = match tag(objects::field(notice, 0)) {
        0 => Level::Debug,
        1 => Level::Info,
        2 => Level::Warning,
        _ => Level::Error,
    };
    let made = Notice::new(level, &part(1), &part(2));
    made.of_group(&part(3))
        .of_topic(&part(4))
        .of_message(&part(5))
}

/// A new `Notice` of the program.
pub(crate) fn notice_object(notice: &Notice) -> u64 {
    let level = match notice.level {
        Level::Debug => 0,
        Level::Info => 1,
        Level::Warning => 2,
        Level::Error => 3,
    };
    let made = [
        values::fields(level, &[], 0),
        text::new(&notice.about),
        text::new(&notice.text),
        text::new(&notice.group),
        text::new(&notice.topic),
        text::new(&notice.message),
    ];
    values::fields(0, &made, 0b11_1111)
}

/// The elements of an array of objects.
pub(crate) fn elements(array: u64) -> Vec<u64> {
    let length = arrays::length(array);
    (0..length)
        .map(|position| arrays::element(array, position))
        .collect()
}

/// The bytes in an `Option[Array[u8]]`.
fn some_bytes(option: u64) -> Option<Vec<u8>> {
    (tag(option) == 0).then(|| bytes::to_vec(objects::field(option, 0)))
}

/// The text in an `Option[String]`.
pub(crate) fn some_text(option: u64) -> Option<String> {
    (tag(option) == 0).then(|| text::string(objects::field(option, 0)))
}

/// An `Option[Array[u8]]`.
fn bytes_object(found: Option<&[u8]>) -> u64 {
    match found {
        Some(found) => text::some_object(bytes::array(found)),
        None => text::none(),
    }
}

/// The headers in an `Array[Header]`.
fn headers(array: u64) -> Vec<Header> {
    let headers = elements(array).into_iter().map(|header| Header {
        name: text::string(objects::field(header, 0)),
        value: bytes::to_vec(objects::field(header, 1)),
    });
    headers.collect()
}

/// The message in a `Message` of the program.
pub(crate) fn record(message: u64) -> Record {
    Record {
        topic: text::string(objects::field(message, 0)),
        key: some_bytes(objects::field(message, 1)),
        value: some_bytes(objects::field(message, 2)),
        headers: headers(objects::field(message, 3)),
    }
}

impl Record {
    /// How many bytes its key and its value have.
    pub(crate) fn size(&self) -> usize {
        let length = |bytes: &Option<Vec<u8>>| bytes.as_ref().map_or(0, Vec::len);
        length(&self.key) + length(&self.value)
    }
}

/// Headers as `librdkafka` takes them.
pub(crate) fn native_headers(headers: &[Header]) -> OwnedHeaders {
    let mut native = OwnedHeaders::new_with_capacity(headers.len());
    for Header { name, value } in headers {
        native = native.insert(message::Header {
            key: name,
            value: Some(value),
        });
    }
    native
}

impl Place {
    /// The place in a `Place` of the program.
    pub(crate) fn from_object(place: u64) -> Place {
        let partition = objects::field(place, 1).cast_signed();
        Place {
            topic: text::string(objects::field(place, 0)).into(),
            partition: i32::try_from(partition).unwrap_or(-1),
            offset: objects::field(place, 2).cast_signed(),
        }
    }

    /// Where a message that we sent is kept. The server may no longer know the offset of one that was sent again.
    pub(crate) fn of(message: &BorrowedMessage<'_>) -> Place {
        Place {
            topic: message.topic().into(),
            partition: message.partition(),
            offset: message.offset().max(-1),
        }
    }

    pub(crate) fn partition(&self) -> Partition {
        Partition {
            topic: Arc::clone(&self.topic),
            number: self.partition,
        }
    }

    /// A new `Place` of the program.
    pub(crate) fn object(&self) -> u64 {
        let made = [
            text::new(&self.topic),
            i64::from(self.partition).cast_unsigned(),
            self.offset.cast_unsigned(),
        ];
        values::fields(0, &made, 0b001)
    }
}

impl Received {
    /// A copy of a message of a partition that `librdkafka` lends us, or `None` if its headers
    /// cannot be read.
    pub(crate) fn of(partition: &Partition, message: &BorrowedMessage<'_>) -> Option<Received> {
        Some(Received {
            place: Place {
                topic: Arc::clone(&partition.topic),
                partition: partition.number,
                offset: message.offset(),
            },
            time: message
                .timestamp()
                .to_millis()
                .unwrap_or_default()
                .saturating_mul(1000),
            key: message.key().map(<[u8]>::to_vec),
            value: message.payload().map(<[u8]>::to_vec),
            headers: native::headers(message)?,
        })
    }

    /// How many bytes its key, its value, and its headers have.
    pub(crate) fn size(&self) -> usize {
        let length = |bytes: &Option<Vec<u8>>| bytes.as_ref().map_or(0, Vec::len);
        let headers = self.headers.iter();
        let headers: usize = headers.map(|one| one.name.len() + one.value.len()).sum();
        length(&self.key) + length(&self.value) + headers
    }

    /// The message in a `Received` of the program, which gives it back.
    pub(crate) fn from_object(received: u64) -> Received {
        Received {
            place: Place::from_object(objects::field(received, 0)),
            time: objects::field(received, 1).cast_signed(),
            key: some_bytes(objects::field(received, 2)),
            value: some_bytes(objects::field(received, 3)),
            headers: headers(objects::field(received, 4)),
        }
    }

    /// A new `Received` of the program.
    pub(crate) fn object(&self) -> u64 {
        let headers = self.headers.iter().map(|Header { name, value }| {
            values::fields(0, &[text::new(name), bytes::array(value)], 0b11)
        });
        let headers: Vec<u64> = headers.collect();
        let made = [
            self.place.object(),
            self.time.cast_unsigned(),
            bytes_object(self.key.as_deref()),
            bytes_object(self.value.as_deref()),
            values::object_array(&headers),
        ];
        values::fields(0, &made, 0b11101)
    }
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;
    use asterion_runtime_values::{bytes, text, values};
    use rdkafka::message::Headers as _;

    use super::{Place, Received, native_headers, record};

    // [PRG-31]
    #[test]
    fn messages_go_from_the_program_and_come_back() {
        let header = values::fields(0, &[text::new("kind"), bytes::array(&[7])], 0b11);
        let made = [
            text::new("orders"),
            text::some_object(bytes::array(b"ada")),
            text::none(),
            values::object_array(&[header]),
        ];
        let message = values::fields(0, &made, 0b1111);
        let sent = record(message);
        assert_eq!(sent.topic, "orders");
        assert_eq!(sent.key.as_deref(), Some(&b"ada"[..]));
        assert_eq!(sent.value, None);
        let native = native_headers(&sent.headers);
        let native = native.get(0);
        assert_eq!((native.key, native.value), ("kind", Some(&[7][..])));

        let place = Place {
            topic: "orders".into(),
            partition: 3,
            offset: 9,
        };
        let came = Received {
            place: place.clone(),
            time: 5,
            key: sent.key,
            value: sent.value,
            headers: sent.headers,
        };
        let given = came.object();
        assert_eq!(Received::from_object(given), came);
        let came = given;
        assert_eq!(Place::from_object(objects::field(came, 0)), place);
        assert_eq!(objects::field(came, 1), 5);
        let bytes_in = |position| super::some_bytes(objects::field(came, position));
        assert_eq!((bytes_in(2), bytes_in(3)), (Some(b"ada".to_vec()), None));
        objects::release(message);
        objects::release(came);
    }
}
