//! What `rdkafka` does not do as we need it, with the functions of `librdkafka` itself.
//!
//! What came over the network is read without `rdkafka`, which panics for a name that is not UTF-8.
//! A client in another language can send such names, and one message must not end a program.

use std::ffi::{CStr, c_char, c_void};
use std::time::Duration;
use std::{ptr, slice};

use rdkafka::bindings::{
    rd_kafka_commit_queue, rd_kafka_header_get_all, rd_kafka_headers_t, rd_kafka_mem_free,
    rd_kafka_memberid, rd_kafka_message_headers, rd_kafka_offsets_for_times,
    rd_kafka_queue_destroy, rd_kafka_queue_get_consumer, rd_kafka_resp_err_t,
};
use rdkafka::client::{Client, ClientContext};
use rdkafka::consumer::{BaseConsumer, Consumer as _, ConsumerContext};
use rdkafka::message::BorrowedMessage;
use rdkafka::topic_partition_list::{Offset, TopicPartitionList};

use crate::member::{Done, Partition};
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
    done(list).into_iter().map(|done| done.partition).collect()
}

/// The partitions in a list, with a place in each.
pub(crate) fn done(list: &TopicPartitionList) -> Vec<Done> {
    // SAFETY: the list is there during the call, and nothing changes it.
    let list = unsafe { &*list.ptr() };
    let length = usize::try_from(list.cnt).unwrap_or_default();
    if list.elems.is_null() {
        return Vec::new();
    }
    // SAFETY: the list has `cnt` elements, one after the other.
    let elements = unsafe { slice::from_raw_parts(list.elems, length) };
    let named = elements.iter().map(|element| Done {
        partition: Partition {
            // SAFETY: the topic is a text that ends with a zero, and the list keeps it.
            topic: unsafe { text(element.topic) }.into(),
            number: element.partition,
        },
        next: element.offset,
    });
    named.collect()
}

/// A list of partitions, with no places in them.
pub(crate) fn list(partitions: &[Partition]) -> TopicPartitionList {
    let mut list = TopicPartitionList::with_capacity(partitions.len());
    for Partition { topic, number } in partitions {
        list.add_partition(topic, *number);
    }
    list
}

/// Whether the servers answered for every partition in a list.
pub(crate) fn is_whole(list: &TopicPartitionList) -> bool {
    list.elements().iter().all(|one| one.error().is_ok())
}

/// Has the servers put a place where `asked` has a time, if they answer for every partition. `rdkafka`
/// has this only for a consumer, which stops before a transaction that is still open.
pub(crate) fn places<C: ClientContext>(
    client: &Client<C>,
    asked: TopicPartitionList,
    limit: Duration,
) -> Option<TopicPartitionList> {
    let limit = i32::try_from(limit.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: the client and the list are there during the call, which waits for the answers.
    let error = unsafe { rd_kafka_offsets_for_times(client.native_ptr(), asked.ptr(), limit) };
    let is_answered = error == rd_kafka_resp_err_t::RD_KAFKA_RESP_ERR_NO_ERROR;
    (is_answered && is_whole(&asked)).then_some(asked)
}

/// Tells the servers what is done. The answer comes to `ConsumerContext::commit_callback`, which
/// it would not if `rdkafka` sent this. The result is whether one will come.
pub(crate) fn tell<C: ConsumerContext>(consumer: &BaseConsumer<C>, done: &[Done]) -> bool {
    let mut list = TopicPartitionList::with_capacity(done.len());
    for Done { partition, next } in done {
        let mut place = list.add_partition(&partition.topic, partition.number);
        // Every number is a place, so this does not fail.
        place.set_offset(Offset::Offset(*next)).ok();
    }
    let client = consumer.client().native_ptr();
    // SAFETY: the client is there as long as the consumer.
    let queue = unsafe { rd_kafka_queue_get_consumer(client) };
    if queue.is_null() {
        return false;
    }
    // SAFETY: all three are there during the call, which copies the list and keeps the queue on its
    // own. Without a function for the answer, it becomes an event in the queue.
    let error = unsafe { rd_kafka_commit_queue(client, list.ptr(), queue, None, ptr::null_mut()) };
    // SAFETY: this ends only our use of the queue.
    unsafe { rd_kafka_queue_destroy(queue) };
    error == rd_kafka_resp_err_t::RD_KAFKA_RESP_ERR_NO_ERROR
}

/// Whether the servers gave a consumer a name in its group that it did not give back yet.
pub(crate) fn is_in_group<C: ConsumerContext>(consumer: &BaseConsumer<C>) -> bool {
    let client = consumer.client().native_ptr();
    // SAFETY: the client is there as long as the consumer.
    let name = unsafe { rd_kafka_memberid(client) };
    if name.is_null() {
        return false;
    }
    // SAFETY: the name ends with a zero, and it is ours now.
    let is_empty = unsafe { CStr::from_ptr(name) }.is_empty();
    // SAFETY: nothing uses the name after this.
    unsafe { rd_kafka_mem_free(client, name.cast()) };
    !is_empty
}
