//! Checks the locals that are marked as kept by the caller (`Holds::Kept`), which have no counts (ARC-19).
//!
//! What such a local has must stay until the function ends, whatever happens to other locals. So it comes from a
//! parameter that the function does not take over, from a part of an object that another such local has, or is a part of
//! the program. Nobody may take it over or change it, because it has no reference that could be handed on. The pass that
//! marks them (`walks.rs` of `asterion-mir-counts`) finds them for the whole function at once. This looks at one statement
//! after the other, and at nothing that the pass found.

use asterion_mir::{Block, Holds, LocalId, Statement, Value};
use asterion_mir::{blocks, ownership};

use crate::check::Reporter;
use crate::mistake::{Place, Rule, What};

/// Checks the marks in a function.
pub(crate) fn check(reporter: &mut Reporter<'_>) {
    let code = reporter.code;
    if code.locals.iter().all(|local| local.holds != Holds::Kept) {
        return;
    }
    let mut kept = Kept { reporter, next: 0 };
    for (position, parameter) in code.parameters.iter().enumerate() {
        if code.taken.has(position) {
            kept.goes_on(*parameter, None);
        }
    }
    kept.block(&code.body);
}

/// Whether a local is marked.
pub(crate) fn is_kept(reporter: &Reporter<'_>, LocalId(local): LocalId) -> bool {
    let position = usize::try_from(local).ok();
    let local = position.and_then(|position| reporter.code.locals.get(position));
    local.is_some_and(|local| local.holds == Holds::Kept)
}

struct Kept<'reporter, 'program> {
    reporter: &'reporter mut Reporter<'program>,
    /// The number of the next statement.
    next: u32,
}

impl Kept<'_, '_> {
    fn is_kept(&self, local: LocalId) -> bool {
        is_kept(self.reporter, local)
    }

    fn refuse(&mut self, local: LocalId, place: Option<Place>) {
        let what = What::Broken(Rule::NotKept);
        self.reporter.about(Some(local), place, what);
    }

    /// Somebody takes the value of a local over, or it gets one that may go. A marked one must not.
    fn goes_on(&mut self, local: LocalId, place: Option<Place>) {
        if self.is_kept(local) {
            self.refuse(local, place);
        }
    }

    fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            self.statement(statement, place);
            for inner in blocks::inner_blocks(statement) {
                self.block(inner);
            }
        }
    }

    fn statement(&mut self, statement: &Statement, place: Place) {
        let here = Some(place);
        match statement {
            // A variable that walks gets its values from marked locals only, and they go nowhere else.
            Statement::Set(local, value) => {
                if self.is_kept(*local) != self.is_kept(*value) {
                    self.refuse(*value, here);
                }
            }
            Statement::Let(local, value) => {
                if self.is_kept(*local) && !self.stays(value) {
                    self.refuse(*local, here);
                }
                let taken = ownership::taken_over(value);
                for taken in taken.into_iter().chain(ownership::changes_argument(value)) {
                    self.goes_on(taken, here);
                }
            }
            Statement::SetGlobal(_, value)
            | Statement::SetField { value, .. }
            | Statement::Return(value)
            | Statement::Unwind { value, .. }
            | Statement::Panic(value, _) => self.goes_on(*value, here),
            Statement::Further(values) => {
                for value in values {
                    self.goes_on(*value, here);
                }
            }
            Statement::Stopped { value, signal, .. } => {
                for given in [*value, *signal] {
                    self.goes_on(given, here);
                }
            }
            Statement::Declare(_)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }

    /// Whether a value stays for as long as the function runs.
    fn stays(&self, value: &Value) -> bool {
        if let Value::Copy(from) | Value::Field(from, _) | Value::Element(from, _) = value {
            self.is_kept(*from)
        } else {
            matches!(value, Value::Static(_))
        }
    }
}
