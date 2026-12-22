//! What came over the network, read from the memory of `librdkafka` without `rdkafka`, which panics
//! for a name that is not UTF-8. A client in another language can send such names, and one message
//! must not end a program.

use std::ffi::{CStr, c_char, c_void};
use std::{ptr, slice};

use rdkafka::TopicPartitionList;
use rdkafka::bindings::{
    rd_kafka_header_get_all, rd_kafka_headers_t, rd_kafka_message_headers, rd_kafka_resp_err_t,
};
use rdkafka::message::BorrowedMessage;

use crate::member::Partition;
use crate::messages::Header;

/// A copy of a text of `librdkafka`. Bytes that are not UTF-8 become `U+FFFD`.
///
/// # Safety
/// `text` is null, or points to bytes that end with a zero and do not change during the call.
pub(crate) unsafe fn text(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: the caller promises it.
    let text = unsafe { CStr::from_ptr(text) };
    text.to_string_lossy().into_owned()
}

/// The headers of a message, or `None` if they cannot be read.
pub(crate) fn headers(message: &BorrowedMessage<'_>) -> Option<Vec<Header>> {
    let mut headers: *mut rd_kafka_headers_t = ptr::null_mut();
    // SAFETY: the message is there during the call, and `headers` is a place for a pointer.
    let error = unsafe { rd_kafka_message_headers(message.ptr(), &raw mut headers) };
    if error == rd_kafka_resp_err_t::RD_KAFKA_RESP_ERR__NOENT {
        return Some(Vec::new());
    }
    if error != rd_kafka_resp_err_t::RD_KAFKA_RESP_ERR_NO_ERROR {
        return None;
    }
    let mut found = Vec::new();
    loop {
        let mut name: *const c_char = ptr::null();
        let mut value: *const c_void = ptr::null();
        let mut length = 0;
        // SAFETY: the headers belong to the message, which is still there, and the rest are places
        // for what the function gives back.
        let error = unsafe {
            rd_kafka_header_get_all(
                headers,
                found.len(),
                &raw mut name,
                &raw mut value,
                &raw mut length,
            )
        };
        // There is no header with this number: that was the last one.
        if error != rd_kafka_resp_err_t::RD_KAFKA_RESP_ERR_NO_ERROR {
            return Some(found);
        }
        found.push(Header {
            // SAFETY: `librdkafka` ends the name with a zero, and the message keeps it.
            name: unsafe { text(name) },
            value: if value.is_null() {
                Vec::new()
            } else {
                // SAFETY: the value has this length, and the message keeps it.
                unsafe { slice::from_raw_parts(value.cast::<u8>(), length) }.to_vec()
            },
        });
    }
}

/// The partitions in a list.
pub(crate) fn partitions(list: &TopicPartitionList) -> Vec<Partition> {
    // SAFETY: the list is there during the call, and nothing changes it.
    let list = unsafe { &*list.ptr() };
    let length = usize::try_from(list.cnt).unwrap_or_default();
    if list.elems.is_null() {
        return Vec::new();
    }
    // SAFETY: the list has `cnt` elements, one after the other.
    let elements = unsafe { slice::from_raw_parts(list.elems, length) };
    let named = elements.iter().map(|element| Partition {
        // SAFETY: the topic is a text that ends with a zero, and the list keeps it.
        topic: unsafe { text(element.topic) },
        number: element.partition,
    });
    named.collect()
}
