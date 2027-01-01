//! What a pool remembers of its server: the types that the database made, and which types the
//! statements need. All of it can change there at any time, so nothing depends on it being right:
//! the server says with every answer what is in it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::sql::Manners;
use crate::value::{self, Type};

/// How many statements a pool remembers.
const STATEMENTS: usize = 256;

/// The longest text that it remembers.
const LONGEST: usize = 64 * 1024;

/// How many types it remembers.
const TYPES: usize = 10_000;

/// What is remembered of a statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Known {
    /// The types that its values need.
    pub(super) places: Vec<Arc<Type>>,
    pub(super) route: Route,
    pub(super) manners: Manners,
}

/// The way of a statement to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Route {
    /// All in one packet: every column has a binary form that the client reads.
    AtOnce,
    /// The server is asked for the types each time.
    InSteps,
    /// For rows that are added to a table: `copy`.
    Copy,
    /// The same with `insert`, for a table that takes no `copy`.
    Insert,
}

#[derive(Default)]
struct State {
    types: BTreeMap<u32, Arc<Type>>,
    statements: BTreeMap<Arc<str>, Entry>,
    /// Counts the uses, so that the oldest one is known.
    uses: u64,
}

struct Entry {
    known: Arc<Known>,
    last: u64,
}

/// What a pool remembers.
pub(crate) struct Memory(Mutex<State>);

impl Memory {
    pub(crate) fn new() -> Memory {
        Memory(Mutex::new(State {
            types: built_in(),
            ..State::default()
        }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is known of a statement.
    pub(super) fn statement(&self, text: &str) -> Option<Arc<Known>> {
        let mut state = self.state();
        state.uses += 1;
        let uses = state.uses;
        let entry = state.statements.get_mut(text)?;
        entry.last = uses;
        Some(Arc::clone(&entry.known))
    }

    pub(super) fn remember(&self, text: &str, known: Known) {
        if text.len() > LONGEST {
            return;
        }
        let mut state = self.state();
        state.uses += 1;
        let entry = Entry {
            known: Arc::new(known),
            last: state.uses,
        };
        state.statements.insert(Arc::from(text), entry);
        if state.statements.len() > STATEMENTS {
            let oldest = state.statements.iter().min_by_key(|(_, entry)| entry.last);
            if let Some(text) = oldest.map(|(text, _)| Arc::clone(text)) {
                state.statements.remove(&text);
            }
        }
    }

    pub(super) fn forget(&self, text: &str) {
        self.state().statements.remove(text);
    }

    /// The types with these numbers, or `None` if one is not known.
    pub(super) fn types(&self, numbers: &[u32]) -> Option<Vec<Arc<Type>>> {
        let state = self.state();
        let types = numbers
            .iter()
            .map(|number| state.types.get(number).map(Arc::clone));
        types.collect()
    }

    /// Whether these numbers are exactly the types in `places`, without making a new list.
    pub(super) fn matches(&self, numbers: &[u32], places: &[Arc<Type>]) -> bool {
        if numbers.len() != places.len() {
            return false;
        }
        let state = self.state();
        numbers.iter().zip(places).all(|(number, place)| {
            state
                .types
                .get(number)
                .is_some_and(|ty| ty.as_ref() == place.as_ref())
        })
    }

    pub(super) fn learn(&self, number: u32, ty: Arc<Type>) {
        let mut state = self.state();
        if state.types.len() >= TYPES {
            state.types = built_in();
        }
        state.types.insert(number, ty);
    }

    /// Forgets the types that the database made, because the server does not know one any more.
    pub(crate) fn forget_types(&self) {
        self.state().types = built_in();
    }
}

fn built_in() -> BTreeMap<u32, Arc<Type>> {
    let all = value::built_in().into_iter();
    all.map(|numbered| (numbered.number, numbered.ty)).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{Known, Memory, Route, STATEMENTS};
    use crate::sql::Manners;
    use crate::value::Type;

    // [PRG-125]
    #[test]
    fn the_statement_that_was_not_used_for_longest_is_forgotten() {
        let memory = Memory::new();
        let known = Known {
            places: Vec::new(),
            route: Route::AtOnce,
            manners: Manners::Clean,
        };
        for number in 0..STATEMENTS {
            memory.remember(&format!("select {number}"), known.clone());
        }
        assert!(memory.statement("select 0").is_some());
        memory.remember("select 'new'", known);
        assert!(memory.statement("select 0").is_some());
        assert!(memory.statement("select 1").is_none());
        assert!(memory.statement("select 2").is_some());
    }

    // [PRG-125]
    #[test]
    fn types_match_their_numbers_without_making_a_list() {
        let memory = Memory::new();
        let places = memory.types(&[23, 25]).unwrap();
        assert!(memory.matches(&[23, 25], &places));
        assert!(!memory.matches(&[23], &places));
        assert!(!memory.matches(&[23, 26], &places));
        memory.learn(99_999, Arc::new(Type::other("mood".to_owned())));
        let places = memory.types(&[99_999]).unwrap();
        assert!(memory.matches(&[99_999], &places));
        assert!(!memory.matches(&[25], &places));
    }
}
