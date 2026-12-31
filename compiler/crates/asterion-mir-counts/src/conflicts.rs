//! Which borrowed values need a reference of their own after all, because what they are read from goes or changes while
//! they are needed.

use asterion_mir::ownership;
use asterion_mir::{LocalId, Statement, Value};

use crate::counts::Counter;
use crate::live::Live;
use crate::output;

impl Counter<'_> {
    /// Computing a value can change cells, or take an array out of its place. `live` is what is needed after it.
    pub(crate) fn runs(&mut self, local: LocalId, value: &Value, live: &Live) {
        if ownership::changes_cells(value) {
            self.changes_cells(live);
        }
        if ownership::runs_code(value) {
            // The code that runs still reads what it gets while it changes a cell.
            let lent = output::lent_by(&Statement::Let(local, value.clone()));
            let from_cells = lent
                .into_iter()
                .filter_map(|lent| self.about.read_from_cell(lent));
            self.conflicts.extend(from_cells);
        }
        if ownership::empties_place(value)
            && let Some(object) = ownership::changes_argument(value)
        {
            self.changes(object, live);
        }
    }

    /// Whether a local that is taken over still lends its value to others that are needed. Those then get a
    /// reference of their own, so that it need not stay.
    pub(crate) fn is_lent_on(&mut self, local: LocalId, lent: &[LocalId], live: &Live) -> bool {
        let borrowers = live.borrowing().chain(lent.iter().copied());
        let borrowers = borrowers.filter_map(|other| self.about.read_from(other, local));
        let borrowers: Vec<LocalId> = borrowers.collect();
        self.conflicts.extend(borrowers.iter().copied());
        !borrowers.is_empty()
    }

    /// Notes a borrowed local that a call takes over, if nobody needs any more what it was read from. `live` is what is
    /// needed after the call.
    pub(crate) fn note_alone(&mut self, local: LocalId, statement: &Statement, live: &Live) {
        let can_change = matches!(statement, Statement::Let(_, value) if ownership::runs_code(value)
            || ownership::changes_argument(value).is_some());
        let ends = |lender| self.about.is_owner(lender) && !live.needs(lender);
        if can_change && self.about.lenders(local).any(ends) {
            self.alone.insert(local);
        }
    }

    /// A local gets another value, or its object changes: what borrows from it has to be an owner.
    pub(crate) fn changes(&mut self, local: LocalId, live: &Live) {
        if live.lends(local) {
            let borrowers = live.borrowing();
            let borrowers = borrowers.filter_map(|other| self.about.read_from(other, local));
            self.conflicts.extend(borrowers);
        }
    }

    /// Any cell can change.
    pub(crate) fn changes_cells(&mut self, live: &Live) {
        let borrowing = live.borrowing();
        let from_cells = borrowing.filter_map(|local| self.about.read_from_cell(local));
        self.conflicts.extend(from_cells);
    }
}
