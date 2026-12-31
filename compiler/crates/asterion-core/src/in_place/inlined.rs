//! Puts the code of functions of the library that change what they get into the step that calls them
//! (TYP-91, decision 0079).
//!
//! `map = map.insert(key, value)` calls a function that first finds the place of the key and then puts the
//! value there. A function cannot change what it gets in place, because it does not know who else has it.
//! With its code in the step, the change is made to the variable itself, and the rest of this pass sees it
//! as it sees `items = array_push(items, x)`: the step becomes `let place = map_find(map, key, compare)`,
//! and then `map = map_put(map, place, key, value)`.
//!
//! This is done for functions of the library whose value is such a change of a parameter, or the record in one
//! with such a change of a field, as `{ ..request, headers: request.headers.push(header) }`, after steps that
//! only calculate, and only where nothing between the read of the variable and the change can change it.

pub(crate) mod changers;
pub(in crate::in_place) mod holds;
mod splice;
