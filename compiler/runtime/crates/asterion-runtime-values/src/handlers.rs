//! Objects of handlers: pairs of a key and a handler, and a link to the parent object (EFF-30).

use asterion_runtime_objects::objects;

use crate::text;

/// The key that links an object of handlers to its parent, where the keys that come after it are
/// looked for (EFF-30).
const PARENT: &[u8] = b"*";

/// The value of the first pair with the key, also in the parents. This is the one search of
/// handlers, which compiled code and the tasks use.
#[must_use]
pub fn find(handlers: u64, key: u64) -> Option<u64> {
    let mut handlers = handlers;
    'objects: while handlers != 0 {
        let pairs = objects::field_count(handlers) / 2;
        for pair in 0..pairs {
            let found = objects::field(handlers, pair * 2);
            let value = objects::field(handlers, pair * 2 + 1);
            if found == key || text::bytes(found) == text::bytes(key) {
                return Some(value);
            }
            if text::bytes(found) == PARENT {
                handlers = value;
                continue 'objects;
            }
        }
        return None;
    }
    None
}
