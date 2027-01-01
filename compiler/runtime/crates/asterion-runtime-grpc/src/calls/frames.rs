//! The messages that come in the body of a call. Each has five bytes before it: whether it was made
//! smaller, and its length.

use bytes::{Buf, Bytes, BytesMut};

use crate::status::{self, Status};

/// The bytes before a message.
const HEAD: usize = 5;

/// A message that came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Message {
    pub(crate) bytes: Bytes,
    /// Whether it was made smaller, with the encoding that the headers name.
    pub(crate) is_small: bool,
}

/// The part of a body that came and that nobody took yet.
#[derive(Debug, Default)]
pub(super) struct Waiting(BytesMut);

impl Waiting {
    pub(super) fn add(&mut self, part: &[u8]) {
        self.0.extend_from_slice(part);
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    /// Takes the next message, if it is here whole. A message longer than `most` is refused as soon
    /// as its length is known, so that it never fills the memory.
    pub(super) fn take(&mut self, most: usize) -> Result<Option<Message>, Status> {
        let Some((head, _)) = self.0.split_at_checked(HEAD) else {
            return Ok(None);
        };
        let Some((&flag, length)) = head.split_first() else {
            return Ok(None);
        };
        let length = length
            .iter()
            .fold(0_usize, |length, byte| length << 8 | usize::from(*byte));
        if flag > 1 {
            let text = format!("a message starts with the byte {flag}, which means nothing");
            return Err(Status::new(status::INTERNAL, text));
        }
        if length > most {
            let text = format!("a message has {length} bytes, but at most {most} are allowed");
            return Err(Status::new(status::RESOURCE_EXHAUSTED, text));
        }
        if self.0.len() < HEAD + length {
            return Ok(None);
        }
        self.0.advance(HEAD);
        let bytes = if length == 0 {
            Bytes::new()
        } else {
            self.0.split_to(length).freeze()
        };
        Ok(Some(Message {
            bytes,
            is_small: flag == 1,
        }))
    }
}

impl Message {
    /// The message with the bytes before it.
    pub(crate) fn framed(&self) -> Bytes {
        if self.bytes.is_empty() {
            return Bytes::from_static(if self.is_small {
                &[1, 0, 0, 0, 0]
            } else {
                &[0, 0, 0, 0, 0]
            });
        }
        let length = u32::try_from(self.bytes.len()).unwrap_or(u32::MAX);
        let mut framed = BytesMut::with_capacity(HEAD + self.bytes.len());
        framed.extend_from_slice(&[u8::from(self.is_small)]);
        framed.extend_from_slice(&length.to_be_bytes());
        framed.extend_from_slice(&self.bytes);
        framed.freeze()
    }
}

#[cfg(test)]
mod tests {
    use super::{Message, Waiting};
    use bytes::Bytes;

    // [PRG-75]
    #[test]
    fn messages_are_taken_when_they_are_whole() {
        let mut waiting = Waiting::default();
        let message = |text: &'static str, is_small| Message {
            bytes: Bytes::from(text),
            is_small,
        };
        let both = [message("tea", false).framed(), message("", true).framed()].concat();
        for (place, byte) in both.iter().enumerate() {
            waiting.0.extend_from_slice(&[*byte]);
            let taken = waiting.take(3).unwrap();
            match place {
                7 => assert_eq!(&taken.unwrap().bytes[..], b"tea"),
                12 => assert!(taken.unwrap().is_small),
                _ => assert_eq!(taken, None),
            }
        }
    }

    // [PRG-75]
    #[test]
    fn a_message_that_is_too_long_is_refused_before_it_comes() {
        let mut waiting = Waiting::default();
        waiting.0.extend_from_slice(&[0, 0, 0, 0, 4]);
        assert_eq!(waiting.take(3).unwrap_err().code, 8);
        let mut wrong = Waiting::default();
        wrong.0.extend_from_slice(&[7, 0, 0, 0, 0]);
        assert_eq!(wrong.take(3).unwrap_err().code, 13);
    }

    // [PRG-75]
    #[test]
    fn an_empty_message_has_a_shared_frame_and_reads_as_no_bytes() {
        let plain = Message {
            bytes: Bytes::new(),
            is_small: false,
        };
        let small = Message {
            bytes: Bytes::new(),
            is_small: true,
        };
        assert_eq!(plain.framed(), Bytes::from_static(&[0, 0, 0, 0, 0]));
        assert_eq!(small.framed(), Bytes::from_static(&[1, 0, 0, 0, 0]));
        assert_eq!(plain.framed(), plain.framed());
        let mut waiting = Waiting::default();
        waiting.0.extend_from_slice(&small.framed());
        let taken = waiting.take(3).unwrap().unwrap();
        assert!(taken.bytes.is_empty() && taken.is_small);
    }
}
