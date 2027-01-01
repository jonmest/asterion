//! Runs the passes on one function.

use asterion_mir::{Function, Static, StaticId};

use crate::passes::made::later;
use crate::passes::{known, masks, place, scalars, thread, tidy, unused, words};

/// How often the passes go round in between.
const PASSES: usize = 12;

/// Runs them on a function until nothing changes, or until a limit.
pub(crate) fn until_nothing_changes(function: &mut Function, statics: &[Static], blank: StaticId) {
    for _ in 0..PASSES {
        if !once(function, statics, blank) {
            break;
        }
    }
}

/// Runs them on a function once. Says whether something changed.
pub(crate) fn once(function: &mut Function, statics: &[Static], blank: StaticId) -> bool {
    let mut has_changed = known::replace(function, statics);
    has_changed |= words::refine(function, statics);
    has_changed |= masks::put(function);
    has_changed |= tidy::tidy(function);
    has_changed |= place::place(function);
    has_changed |= thread::thread(function);
    has_changed |= later::make_later(function);
    has_changed |= scalars::take_apart(function, statics, blank);
    has_changed |= unused::remove(function);
    has_changed
}
