//! The messages that come in the body of a call. Each has five bytes before it: whether it was made
//! smaller, and its length.

use std::collections::VecDeque;
use std::mem;
use std::slice;

use asterion_runtime_values::arrays;
use asterion_runtime_values::bytes as value_bytes;
use bytes::Bytes;

use crate::status::{self, Status};

/// The bytes before a message.
const HEAD: usize = 5;

/// The bytes of a message that came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MessageBytes {
    /// An empty message.
    Empty,
    /// A message within one chunk of HTTP/2.
    One(Bytes),
    /// A message that spans several chunks.
    Many(Vec<Bytes>),
}

impl MessageBytes {
    /// The chunks of the message, in order.
    pub(crate) fn parts(&self) -> &[Bytes] {
        match self {
            MessageBytes::Empty => &[],
            MessageBytes::One(bytes) => slice::from_ref(bytes),
            MessageBytes::Many(parts) => parts,
        }
    }
}

/// A message that came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Message {
    pub(crate) bytes: MessageBytes,
    /// Whether it was made smaller, with the encoding that the headers name.
    pub(crate) is_small: bool,
}

/// The part of a body that came and that nobody took yet.
#[derive(Debug, Default)]
pub(super) struct Waiting {
    parts: VecDeque<Bytes>,
    length: usize,
}

impl Waiting {
    pub(super) fn add(&mut self, part: Bytes) {
        if part.is_empty() {
            return;
        }
        self.length = self.length.saturating_add(part.len());
        self.parts.push_back(part);
    }

    pub(super) fn len(&self) -> usize {
        self.length
    }

    /// The first five bytes, which may span chunks.
    fn header(&self) -> Option<[u8; HEAD]> {
        if self.length < HEAD {
            return None;
        }
        let mut head = [0_u8; HEAD];
        let mut at = 0_usize;
        for part in &self.parts {
            let count = part.len().min(HEAD.saturating_sub(at));
            let Some(source) = part.get(..count) else {
                return None;
            };
            let Some(destination) = head.get_mut(at..at.saturating_add(count)) else {
                return None;
            };
            destination.copy_from_slice(source);
            at = at.saturating_add(count);
            if at == HEAD {
                return Some(head);
            }
        }
        None
    }

    /// Drops `count` bytes from the front.
    fn skip(&mut self, mut count: usize) {
        while count > 0 {
            let Some(front) = self.parts.front() else {
                break;
            };
            let take = count.min(front.len());
            if take == front.len() {
                drop(self.parts.pop_front());
            } else if let Some(front) = self.parts.front_mut() {
                let rest = front.split_off(take);
                *front = rest;
            }
            count -= take;
            self.length -= take;
        }
    }

    /// Takes `count` bytes from the front, as chunks.
    fn take_parts(&mut self, mut count: usize) -> Vec<Bytes> {
        let mut parts = Vec::new();
        while count > 0 {
            let Some(front) = self.parts.front() else {
                break;
            };
            let take = count.min(front.len());
            if take == front.len() {
                let Some(part) = self.parts.pop_front() else {
                    break;
                };
                parts.push(part);
            } else if let Some(front) = self.parts.front_mut() {
                let rest = front.split_off(take);
                let part = mem::replace(front, rest);
                parts.push(part);
            }
            count -= take;
            self.length -= take;
        }
        parts
    }

    /// Takes `count` bytes from the front, without copying one chunk.
    fn take_bytes(&mut self, count: usize) -> MessageBytes {
        if count == 0 {
            return MessageBytes::Empty;
        }
        let fits = self.parts.front().is_some_and(|front| front.len() >= count);
        if fits {
            let part = match self.parts.front_mut() {
                Some(front) => front.split_to(count),
                None => Bytes::new(),
            };
            if self.parts.front().is_some_and(Bytes::is_empty) {
                drop(self.parts.pop_front());
            }
            self.length -= count;
            return MessageBytes::One(part);
        }
        MessageBytes::Many(self.take_parts(count))
    }

    /// Takes the next message, if it is here whole. A message longer than `most` is refused as soon
    /// as its length is known, so that it never fills the memory.
    pub(super) fn take(&mut self, most: usize) -> Result<Option<Message>, Status> {
        let Some(head) = self.header() else {
            return Ok(None);
        };
        let Some(&flag) = head.first() else {
            return Ok(None);
        };
        let length = head
            .iter()
            .skip(1)
            .fold(0_usize, |length, byte| length << 8 | usize::from(*byte));
        if flag > 1 {
            let text = format!("a message starts with the byte {flag}, which means nothing");
            return Err(Status::new(status::INTERNAL, text));
        }
        if length > most {
            let text = format!("a message has {length} bytes, but at most {most} are allowed");
            return Err(Status::new(status::RESOURCE_EXHAUSTED, text));
        }
        let Some(total) = HEAD.checked_add(length) else {
            return Ok(None);
        };
        if self.length < total {
            return Ok(None);
        }
        self.skip(HEAD);
        let bytes = self.take_bytes(length);
        Ok(Some(Message {
            bytes,
            is_small: flag == 1,
        }))
    }
}

/// The frame of an `Array[u8]` of the program, with its five bytes before it, in one buffer.
pub(crate) fn framed_array(message: u64, is_small: bool) -> Bytes {
    let length = arrays::length(message);
    if length == 0 {
        return Bytes::from_static(if is_small {
            &[1, 0, 0, 0, 0]
        } else {
            &[0, 0, 0, 0, 0]
        });
    }
    let length = u32::try_from(length).unwrap_or(u32::MAX);
    let [first, second, third, fourth] = length.to_be_bytes();
    let header = [u8::from(is_small), first, second, third, fourth];
    Bytes::from(value_bytes::to_vec_prefixed(message, &header))
}

impl Message {
    #[cfg(test)]
    pub(crate) fn framed(&self) -> Bytes {
        let parts = self.bytes.parts();
        let length: usize = parts.iter().map(Bytes::len).sum();
        if length == 0 {
            return Bytes::from_static(if self.is_small {
                &[1, 0, 0, 0, 0]
            } else {
                &[0, 0, 0, 0, 0]
            });
        }
        let length = u32::try_from(length).unwrap_or(u32::MAX);
        let [first, second, third, fourth] = length.to_be_bytes();
        let mut framed = Vec::with_capacity(HEAD + length_usize(parts));
        framed.extend_from_slice(&[u8::from(self.is_small), first, second, third, fourth]);
        for part in parts {
            framed.extend_from_slice(part);
        }
        Bytes::from(framed)
    }
}

#[cfg(test)]
fn length_usize(parts: &[Bytes]) -> usize {
    parts.iter().map(Bytes::len).sum()
}

#[cfg(test)]
mod tests {
    use super::{Message, MessageBytes, Waiting, framed_array};
    use asterion_runtime_objects::objects;
    use asterion_runtime_values::bytes as value_bytes;
    use bytes::Bytes;

    fn message(text: &'static str, is_small: bool) -> Message {
        let bytes = if text.is_empty() {
            MessageBytes::Empty
        } else {
            MessageBytes::One(Bytes::from_static(text.as_bytes()))
        };
        Message { bytes, is_small }
    }

    // [PRG-75]
    #[test]
    fn messages_are_taken_when_they_are_whole() {
        let mut waiting = Waiting::default();
        let both = [message("tea", false).framed(), message("", true).framed()].concat();
        for (place, byte) in both.iter().enumerate() {
            waiting.add(Bytes::copy_from_slice(&[*byte]));
            let taken = waiting.take(3).unwrap();
            match place {
                7 => assert_eq!(taken.unwrap().bytes.parts().concat(), b"tea"),
                12 => assert!(taken.unwrap().is_small),
                _ => assert_eq!(taken, None),
            }
        }
    }

    // [PRG-75]
    #[test]
    fn a_message_that_is_too_long_is_refused_before_it_comes() {
        let mut waiting = Waiting::default();
        waiting.add(Bytes::from_static(&[0, 0, 0, 0, 4]));
        assert_eq!(waiting.take(3).unwrap_err().code, 8);
        let mut wrong = Waiting::default();
        wrong.add(Bytes::from_static(&[7, 0, 0, 0, 0]));
        assert_eq!(wrong.take(3).unwrap_err().code, 13);
    }

    // [PRG-75]
    #[test]
    fn an_empty_message_has_a_shared_frame_and_reads_as_no_bytes() {
        let plain = message("", false);
        let small = message("", true);
        assert_eq!(plain.framed(), Bytes::from_static(&[0, 0, 0, 0, 0]));
        assert_eq!(small.framed(), Bytes::from_static(&[1, 0, 0, 0, 0]));
        assert_eq!(plain.framed(), plain.framed());
        let mut waiting = Waiting::default();
        waiting.add(small.framed());
        let taken = waiting.take(3).unwrap().unwrap();
        assert!(taken.bytes.parts().is_empty() && taken.is_small);
    }

    // [PRG-75]
    #[test]
    fn a_message_spread_over_chunks_is_not_copied_before_it_is_taken() {
        let first = Bytes::from_static(&[0, 0, 0, 0, 5, 1, 2]);
        let second = Bytes::from_static(&[3, 4, 5]);
        let mut waiting = Waiting::default();
        waiting.add(Bytes::from_static(&[0, 0, 0, 0, 2, 9]));
        waiting.add(Bytes::from_static(&[9]));
        let taken = waiting.take(3).unwrap().unwrap();
        assert_eq!(taken.bytes.parts().concat(), [9, 9]);
        assert_eq!(taken.bytes.parts().len(), 2);
        let before = second.as_ptr();
        waiting.add(first);
        waiting.add(second);
        let taken = waiting.take(9).unwrap().unwrap();
        let parts = taken.bytes.parts();
        assert_eq!(parts.concat(), [1, 2, 3, 4, 5]);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[1].as_ptr(), before);
    }

    // [PRG-75]
    #[test]
    fn a_header_spread_over_chunks_is_read_as_one() {
        let mut waiting = Waiting::default();
        waiting.add(Bytes::from_static(&[0, 0]));
        wait_then_take(&mut waiting);
    }

    fn wait_then_take(waiting: &mut Waiting) {
        waiting.add(Bytes::from_static(&[0]));
        waiting.add(Bytes::from_static(&[0, 2]));
        assert_eq!(waiting.take(3).unwrap(), None);
        waiting.add(Bytes::from_static(&[7, 8]));
        let taken = waiting.take(3).unwrap().unwrap();
        assert_eq!(taken.bytes.parts().concat(), [7, 8]);
    }

    // [PRG-75]
    #[test]
    fn an_outgoing_frame_is_made_directly_from_the_array() {
        let array = value_bytes::array(&[7, 8, 255]);
        let framed = framed_array(array, true);
        assert_eq!(&framed[..], &[1, 0, 0, 0, 3, 7, 8, 255]);
        objects::release(array);
        let empty = value_bytes::array(&[]);
        assert_eq!(
            framed_array(empty, false),
            Bytes::from_static(&[0, 0, 0, 0, 0])
        );
        objects::release(empty);
    }
}
