//! Objects of handlers: pairs of a key and a handler, and a link to the parent object (EFF-30).

use asterion_abi::{HANDLERS, Kind, Shape};
use asterion_runtime_objects::objects;

use crate::text;

/// The key that links an object of handlers to its parent, where the keys that come after it are
/// looked for (EFF-30).
const PARENT: &[u8] = b"*";

/// The value of the first pair with the key, also in the parents. This is the one search of
/// handlers, which compiled code and the tasks use.
#[must_use]
pub fn find(handlers: u64, key: u64) -> Option<u64> {
    let key_bytes = text::bytes(key);
    let mut handlers = handlers;
    'objects: while handlers != 0 {
        let pairs = objects::field_count(handlers) / 2;
        for pair in 0..pairs {
            let found = objects::field(handlers, pair * 2);
            let value = objects::field(handlers, pair * 2 + 1);
            if found == key {
                return Some(value);
            }
            let found_bytes = text::bytes(found);
            if found_bytes == key_bytes {
                return Some(value);
            }
            if found_bytes == PARENT {
                handlers = value;
                continue 'objects;
            }
        }
        return None;
    }
    None
}

/// Whether one of these handlers is one of the program that has this clause, also among those that a
/// row variable stands for and in the parents.
#[must_use]
pub fn have_clause(handlers: u64, clause: u64) -> bool {
    let pairs = objects::field_count(handlers) / 2;
    (0..pairs).any(|pair| {
        let value = objects::field(handlers, pair * 2 + 1);
        if value == 0 {
            return false;
        }
        if are_handlers(value) {
            return have_clause(value, clause);
        }
        let fields = objects::field_count(value);
        is_of_program(value) && (0..fields).any(|field| objects::field(value, field) == clause)
    })
}

/// Whether an object is one of handlers, which starts with a key, and not a handler, which starts
/// with a clause.
fn are_handlers(object: u64) -> bool {
    objects::field_count(object) == 0
        || shape(objects::field(object, 0)).is_some_and(|first| first.kind == Kind::Text)
}

/// Whether a `handle` of the program made a handler. Those of the runtime library have another tag.
fn is_of_program(handler: u64) -> bool {
    shape(handler).is_some_and(|shape| shape.tag == HANDLERS)
}

fn shape(object: u64) -> Option<Shape> {
    objects::shape_of(object)
}

#[cfg(test)]
mod tests {
    use asterion_abi::HANDLERS;
    use asterion_runtime_objects::objects;

    use super::{find, have_clause};
    use crate::{text, values};

    // [PRG-100]
    #[test]
    fn a_key_is_found_before_its_parent_and_by_its_text() {
        let same = text::new("a");
        let key = text::new("a");
        let missing = text::new("b");
        let star = text::new("*");
        let value = values::fields(0, &[], 0);
        let parent = values::fields(HANDLERS, &[same, value], 0b11);
        let handlers = values::fields(HANDLERS, &[text::new("x"), 0, star, parent], 0b1101);
        let found = find(handlers, key).unwrap_or(0);
        assert_eq!(found, value);
        assert_eq!(find(handlers, missing), None);
        objects::release(handlers);
        objects::release(key);
        objects::release(missing);
    }

    // [PRG-100]
    #[test]
    fn a_clause_of_the_program_is_found_behind_marks_and_parents_and_one_of_the_library_is_not() {
        let clauses: Vec<u64> = (0..3).map(|_| values::fields(0, &[], 0)).collect();
        let [own, of_library, other] = clauses[..] else {
            panic!("three clauses")
        };
        let of_program = values::fields(HANDLERS, &[own], 1);
        let library = values::fields(0, &[of_library], 1);
        let outer = values::fields(0, &[text::new("Stock"), of_program], 0b11);
        let row = values::fields(HANDLERS, &[text::new("&E"), outer], 0b11);
        let all = [text::new("Files"), library, text::new("*"), row];
        let all = values::fields(HANDLERS, &all, 0b1111);
        assert!(have_clause(all, own));
        assert!(!have_clause(all, of_library));
        assert!(!have_clause(all, other));
    }
}
