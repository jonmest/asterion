//! The checks along the ways through a function: every local has a value where it is used, and,
//! after the counts are added, every reference that a local owns is let go of or handed over
//! exactly once before each end of the function (ARC-19).
//!
//! The walk goes through the statements in their order and keeps what each local holds on all ways
//! that reach the current statement. Where ways meet (after an `if`, a `switch`, a block that
//! `Break` leaves, and at the start of each round of a loop), they must agree on how many
//! references each local owns; what else they disagree on becomes `Mixed`, which may not be used.
//! A loop is walked again until what holds at its start no longer changes.

use std::mem;

use crate::counts;
use crate::tree::{Block, Class, LabelId, LocalId, Statement, Value};
use crate::verify::check::{Reporter, Stage};
use crate::verify::mistake::{Place, Since, What};
use crate::verify::state::{self, Disagreement, Flow, Held, Slot};
use crate::verify::structure;

/// How often a loop is walked at most until what holds at its start settles.
const ROUNDS: usize = 4;

/// Checks the ways through a function.
pub(crate) fn check(reporter: &mut Reporter<'_>, stage: Stage) {
    let code = reporter.code;
    let nothing = Slot {
        held: Held::Nothing,
        since: Since(None),
    };
    let mut slots = vec![nothing; code.locals.len()];
    for parameter in &code.parameters {
        let slot = position(*parameter).and_then(|position| slots.get_mut(position));
        if let Some(slot) = slot {
            slot.held = Held::Borrowed;
        }
    }
    let mut walker = Walker {
        reporter,
        stage,
        flow: Some(slots),
        frames: Vec::new(),
        next: 0,
        last_call: None,
        ending: false,
    };
    walker.block(&code.body);
    if walker.flow.is_some() {
        walker.reporter.about(None, None, What::NoReturn);
    }
}

/// A loop or block around the current statement.
struct Frame {
    label: LabelId,
    /// The loop or block itself.
    place: Place,
    /// What holds on the ways that `Break` leaves it.
    breaks: Flow,
    /// What holds on the ways that `Continue` starts its next round.
    continues: Flow,
}

/// The state of the walk.
struct Walker<'reporter, 'program> {
    reporter: &'reporter mut Reporter<'program>,
    stage: Stage,
    /// What holds before the current statement.
    flow: Flow,
    /// The loops and blocks around it, the innermost last.
    frames: Vec<Frame>,
    /// The number of the next statement.
    next: u32,
    /// The local of the last call that gives a stop signal, which a `Stopped` after it is about.
    last_call: Option<LocalId>,
    /// Whether the statement before was a call that never comes back: only a `Stopped` goes on.
    ending: bool,
}

impl Walker<'_, '_> {
    fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            self.statement(statement, place);
        }
        self.end_way();
    }

    /// After a call that never comes back, no way goes on except into the `Stopped` after it.
    fn end_way(&mut self) {
        if mem::take(&mut self.ending) {
            self.flow = None;
        }
    }

    fn statement(&mut self, statement: &Statement, place: Place) {
        if !matches!(statement, Statement::Stopped { .. }) {
            self.end_way();
        }
        match statement {
            Statement::Let(local, value) => self.define(*local, value, place),
            Statement::Declare(local) => self.give(*local, Held::Nothing, place),
            Statement::Set(local, value) => {
                self.hand_over(*value, place);
                let held = self.new_value(*local);
                self.give(*local, held, place);
            }
            Statement::SetGlobal(_, value) => self.hand_over(*value, place),
            Statement::SetField { object, value, .. } => {
                self.use_local(*object, place);
                self.hand_over(*value, place);
            }
            Statement::If {
                condition,
                then,
                otherwise,
            } => {
                self.use_local(*condition, place);
                self.branches(&[then, otherwise], place);
            }
            Statement::Switch { value, cases } => {
                self.use_local(*value, place);
                let cases: Vec<&Block> = cases.iter().collect();
                self.branches(&cases, place);
            }
            Statement::Loop(label, body) => self.loop_statement(*label, body, place),
            Statement::Labeled(label, body) => self.labeled(*label, body, place),
            Statement::Break(label) | Statement::Continue(label) => self.leave(statement, *label),
            Statement::Return(value) => {
                self.hand_over(*value, place);
                self.end(place);
            }
            Statement::Unwind { value, signal } => {
                self.hand_over(*value, place);
                self.use_local(*signal, place);
                self.end(place);
            }
            Statement::Stopped {
                value,
                signal,
                then,
            } => self.stopped([*value, *signal], then, place),
            Statement::TailCall(_, arguments) => {
                for argument in arguments {
                    self.use_local(*argument, place);
                }
                self.end(place);
            }
            Statement::Panic(message) => {
                self.hand_over(*message, place);
                self.end(place);
            }
            Statement::Dup(local) => self.dup(*local, place),
            Statement::Drop(local) => self.drop_local(*local, place),
        }
    }

    /// `Let`: the value reads or takes over its operands, and the local holds what it gives.
    fn define(&mut self, local: LocalId, value: &Value, place: Place) {
        let taken = counts::taken_over(value);
        for operand in structure::operands(value) {
            if taken.contains(&operand) {
                self.hand_over(operand, place);
            } else {
                self.use_local(operand, place);
            }
        }
        if self.reporter.ends.never_returns(value) {
            self.ending = true;
            if counts::gives_signal(value) {
                self.last_call = Some(local);
            }
            return;
        }
        let held = if counts::is_borrowed(value) {
            Held::Borrowed
        } else {
            self.new_value(local)
        };
        self.give(local, held, place);
        if counts::gives_signal(value) {
            self.last_call = Some(local);
        }
    }

    /// A block that `Break` can leave.
    fn labeled(&mut self, label: LabelId, body: &Block, place: Place) {
        self.frames.push(Frame {
            label,
            place,
            breaks: None,
            continues: None,
        });
        self.block(body);
        let breaks = self.frames.pop().and_then(|frame| frame.breaks);
        let fallen = self.flow.take();
        self.flow = self.meet(fallen, breaks, place);
    }

    /// `Stopped`: on the way into its block, the call just before gave back zero and no reference,
    /// and the value and the signal that it gave instead are in locals without counts.
    fn stopped(&mut self, given: [LocalId; 2], then: &Block, place: Place) {
        let ending = mem::take(&mut self.ending);
        let before = if ending { None } else { self.flow.clone() };
        if let Some(call) = self.last_call.take()
            && let Some(slot) = self.slot(call)
        {
            *slot = Slot::at(Held::Nothing, place);
        }
        for local in given {
            let held = self.new_value(local);
            self.give(local, held, place);
        }
        self.block(then);
        let after = self.flow.take();
        self.flow = self.meet(before, after, place);
    }

    /// What a local holds when it gets a value with a reference of its own.
    fn new_value(&self, local: LocalId) -> Held {
        if self.is_counted(local) {
            Held::Owned(1)
        } else {
            Held::Borrowed
        }
    }

    /// Gives a local what it holds now. Its old value must not have references that it owns.
    fn give(&mut self, local: LocalId, held: Held, place: Place) {
        let Some(slot) = self.slot(local) else {
            return;
        };
        let old = *slot;
        *slot = Slot::at(held, place);
        if old.held.owned() > 0 {
            let owned = old.held.owned();
            let what = What::Overwritten {
                owned,
                since: old.since,
            };
            self.reporter.about(Some(local), Some(place), what);
        }
    }

    /// Reads a local, which must have a value that may still be alive.
    fn use_local(&mut self, local: LocalId, place: Place) {
        let Some(slot) = self.slot(local) else {
            return;
        };
        let what = match slot.held {
            Held::Borrowed | Held::Owned(_) => return,
            Held::Nothing => What::NoValue,
            Held::Mixed => What::MaybeNoValue(slot.since),
            Held::Released => What::UsedAfterRelease(slot.since),
        };
        self.reporter.about(Some(local), Some(place), what);
    }

    /// Hands over a reference that the local owns: to an object, `Set`, or the caller.
    fn hand_over(&mut self, local: LocalId, place: Place) {
        if !self.is_counted(local) {
            self.use_local(local, place);
            return;
        }
        self.use_types(local, place);
        let left = self.left_after(local);
        let Some(slot) = self.slot(local) else {
            return;
        };
        let what = match slot.held {
            Held::Owned(count) => {
                *slot = Slot::at(fewer(count, left), place);
                return;
            }
            Held::Borrowed => What::HandOverNotOwned(slot.since),
            Held::Nothing => What::NoValue,
            Held::Mixed => What::MaybeNoValue(slot.since),
            Held::Released => What::UsedAfterRelease(slot.since),
        };
        self.reporter.about(Some(local), Some(place), what);
    }

    fn dup(&mut self, local: LocalId, place: Place) {
        if !self.may_count(local, place) {
            return;
        }
        self.use_local(local, place);
        let Some(slot) = self.slot(local) else {
            return;
        };
        match slot.held {
            Held::Borrowed => *slot = Slot::at(Held::Owned(1), place),
            Held::Owned(count) => *slot = Slot::at(Held::Owned(count.saturating_add(1)), place),
            Held::Nothing | Held::Mixed | Held::Released => {}
        }
    }

    fn drop_local(&mut self, local: LocalId, place: Place) {
        if !self.may_count(local, place) {
            return;
        }
        let left = self.left_after(local);
        let Some(slot) = self.slot(local) else {
            return;
        };
        let what = match slot.held {
            Held::Owned(count) => {
                *slot = Slot::at(fewer(count, left), place);
                return;
            }
            Held::Borrowed | Held::Released => What::ReleaseNotOwned(slot.since),
            Held::Nothing => What::ReleaseWithoutValue,
            Held::Mixed => What::MaybeNoValue(slot.since),
        };
        self.reporter.about(Some(local), Some(place), what);
    }

    /// Whether `Dup` or `Drop` may change the count of a local here, after reporting why not.
    fn may_count(&mut self, local: LocalId, place: Place) -> bool {
        let what = match (self.stage, self.reporter.class(local)) {
            (_, None) => return false,
            (Stage::Lowered, Some(_)) => What::CountTooEarly,
            (Stage::Counted, Some(Class::Number)) => What::CountOfNumber,
            (Stage::Counted, Some(Class::Object | Class::Unknown { .. })) => {
                self.use_types(local, place);
                return true;
            }
        };
        self.reporter.about(Some(local), Some(place), what);
        false
    }

    /// A local whose class depends on a type parameter needs the local with the bits whenever its
    /// count changes.
    fn use_types(&mut self, local: LocalId, place: Place) {
        if let Some(Class::Unknown { types, .. }) = self.reporter.class(local) {
            self.use_local(types, place);
        }
    }

    /// An end of the function: no local may own a reference any more.
    fn end(&mut self, place: Place) {
        let Some(slots) = self.flow.take() else {
            return;
        };
        for (position, slot) in slots.iter().enumerate() {
            let owned = slot.held.owned();
            let Ok(id) = u32::try_from(position) else {
                break;
            };
            if owned > 0 {
                let what = What::LeftOwned {
                    owned,
                    since: slot.since,
                };
                self.reporter.about(Some(LocalId(id)), Some(place), what);
            }
        }
    }

    /// The blocks of an `if` or a `switch`, each from what holds before it.
    fn branches(&mut self, blocks: &[&Block], place: Place) {
        let before = self.flow.take();
        let mut after = None;
        for block in blocks {
            self.flow.clone_from(&before);
            self.block(block);
            let ended = self.flow.take();
            after = self.meet(after, ended, place);
        }
        self.flow = after;
    }

    /// A loop, walked until what holds at the start of its rounds settles.
    fn loop_statement(&mut self, label: LabelId, body: &Block, place: Place) {
        let entry = self.flow.take();
        let (start, found) = (self.next, self.reporter.mistakes.len());
        let mut head = entry.clone();
        for round in 1..=ROUNDS {
            self.next = start;
            self.reporter.mistakes.truncate(found);
            self.frames.push(Frame {
                label,
                place,
                breaks: None,
                continues: None,
            });
            self.flow.clone_from(&head);
            self.block(body);
            let frame = self.frames.pop();
            let (breaks, continues) =
                frame.map_or((None, None), |frame| (frame.breaks, frame.continues));
            let fallen = self.flow.take();
            let again = self.meet(fallen, continues, place);
            let next = self.meet(entry.clone(), again, place);
            if state::same_holdings(&next, &head) || round == ROUNDS {
                self.flow = breaks;
                return;
            }
            head = next;
        }
    }

    /// `Break` or `Continue`: what holds goes to the end or the start of the loop or block.
    fn leave(&mut self, statement: &Statement, label: LabelId) {
        let flow = self.flow.take();
        let found = self.frames.iter().rposition(|frame| frame.label == label);
        let Some(position) = found else {
            return;
        };
        let Some(frame) = self.frames.get_mut(position) else {
            return;
        };
        let place = frame.place;
        let mut disagreements = Vec::new();
        if matches!(statement, Statement::Continue(_)) {
            frame.continues = state::meet(frame.continues.take(), flow, &mut disagreements);
        } else {
            frame.breaks = state::meet(frame.breaks.take(), flow, &mut disagreements);
        }
        self.report(disagreements, place);
    }

    /// What holds where two ways meet, after reporting what they disagree on.
    fn meet(&mut self, one: Flow, other: Flow, place: Place) -> Flow {
        let mut disagreements = Vec::new();
        let met = state::meet(one, other, &mut disagreements);
        self.report(disagreements, place);
        met
    }

    fn report(&mut self, disagreements: Vec<Disagreement>, place: Place) {
        for disagreement in disagreements {
            let Ok(id) = u32::try_from(disagreement.local) else {
                continue;
            };
            let what = What::Unbalanced {
                one: disagreement.one,
                other: disagreement.other,
            };
            self.reporter.about(Some(LocalId(id)), Some(place), what);
        }
    }

    /// What a local holds here, if a way reaches here and the local exists.
    fn slot(&mut self, local: LocalId) -> Option<&mut Slot> {
        let position = position(local)?;
        self.flow.as_mut()?.get_mut(position)
    }

    /// What a local holds once it owns no references any more: a parameter is still borrowed from
    /// the caller, and the value of another local is gone.
    fn left_after(&self, local: LocalId) -> Held {
        if self.reporter.code.parameters.contains(&local) {
            Held::Borrowed
        } else {
            Held::Released
        }
    }

    /// Whether the check counts the references of a local.
    fn is_counted(&self, local: LocalId) -> bool {
        self.stage == Stage::Counted && self.reporter.class(local).is_some_and(Class::is_counted)
    }
}

/// What a local holds after it let go of one of `count` references, where `left` is what it holds
/// once it owns none.
fn fewer(count: u32, left: Held) -> Held {
    match count.saturating_sub(1) {
        0 => left,
        more => Held::Owned(more),
    }
}

fn position(LocalId(local): LocalId) -> Option<usize> {
    usize::try_from(local).ok()
}
