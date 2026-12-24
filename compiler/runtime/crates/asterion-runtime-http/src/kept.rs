//! The bytes that a reader of a stream gave back, as `std/net/remote` gives back what came after an
//! event (PRG-24). They are kept by the number of the stream, outside of the objects of the
//! program, so that none is left alive when the program ends.

use std::collections::BTreeMap;
use std::sync::Mutex;

use asterion_runtime_objects::objects;
use asterion_runtime_values::bytes;

/// The bytes given back, by the number of the stream.
static KEPT: Mutex<BTreeMap<u64, Vec<u8>>> = Mutex::new(BTreeMap::new());

/// The number of a stream, its first field.
fn number(stream: u64) -> u64 {
    objects::field(stream, 0)
}

/// The bytes given back for the stream, which are then forgotten, as an array of `u8`.
pub fn kept(stream: u64) -> u64 {
    let taken = KEPT
        .lock()
        .ok()
        .and_then(|mut kept| kept.remove(&number(stream)));
    bytes::array(&taken.unwrap_or_default())
}

/// Gives back bytes for the stream. Empty bytes forget what was given back before.
pub fn keep(stream: u64, array: u64) {
    let given = bytes::to_vec(array);
    if let Ok(mut kept) = KEPT.lock() {
        if given.is_empty() {
            kept.remove(&number(stream));
        } else {
            kept.insert(number(stream), given);
        }
    }
}

/// Forgets the bytes given back for the stream `number`, which is closed.
pub(crate) fn forget(number: u64) {
    if let Ok(mut kept) = KEPT.lock() {
        kept.remove(&number);
    }
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;
    use asterion_runtime_values::bytes;
    use asterion_runtime_values::values;

    use super::{keep, kept};

    #[test]
    fn bytes_given_back_come_once() {
        let stream = values::fields(0, &[912_345, 200], 0);
        let given = bytes::array(&[1, 2]);
        keep(stream, given);
        objects::release(given);
        let first = kept(stream);
        assert_eq!(bytes::to_vec(first), vec![1, 2]);
        let second = kept(stream);
        assert!(bytes::to_vec(second).is_empty());
        objects::release(first);
        objects::release(second);
        objects::release(stream);
    }
}
