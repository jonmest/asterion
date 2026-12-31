//! Adds reference counts to MIR (ARC-14): `Dup` where a value gets another owner, and `Drop` where an owner lets
//! go of it. The check of MIR (ARC-19) proves the result for every function, on every way through it.
//!
//! # The rule
//!
//! A reference is owned by exactly one local at a time, or by an object, a value outside of functions, or the
//! caller. **A local owns a reference exactly as long as something after it still needs the value.** So the walk
//! goes through the code from its end to its start and knows at each place what is still needed (`live.rs`):
//!
//! - Where a value is handed over (to a new object, array, or closure, to `Set`, `SetField`, or `SetGlobal`, to
//!   the caller with `Return` or `Unwind`, or to a function that takes it over, see `takes.rs`), the local gives
//!   its own reference away if nobody needs it any more. Otherwise, a `Dup` right before makes another one.
//! - A statement that reads a value for the last time is followed by the `Drop`. Where only one way of a branch
//!   needs a value, the others begin with its `Drop`. The same holds for a `Stopped` and the code after it.
//! - A variable that gets a new value with `Set` has let go of the old one already, after its last use. So the
//!   function that computes the new value from the old one can be the only one that has it.
//! - `Let` of a new value (a call, a new object, text from the runtime library, a static object) makes the local
//!   the owner of the one reference that the value comes with.
//! - A local that is read from somewhere else (`Copy`, `Field`, `Element`, `Global`, or a handler that is looked
//!   up in an object of handlers) borrows the value if it can (`about.rs`): no count changes, and what it was read from is needed as long as the local is. Otherwise a
//!   `Dup` right after the `Let` makes it an owner. A `Copy` of a local that nobody needs any more takes its
//!   reference over.
//! - A parameter is borrowed, if the function does not take it over: the caller keeps its reference. A variable that
//!   only walks through such a parameter needs no counts either (`lent/walks.rs`), and
//!   neither do its handlers in an object of handlers for another function (`lent/rows.rs`).
//! - A call that was stopped gives back zero, so in the block of the `Stopped` after it, its local has no value.
//!   The value that `Stopped` gives is in a local without counts: it holds the one reference of the result of a
//!   `handle`, which the code passes on as it is, to `Unwind` or to the `Set` of the result of the `handle`.
//! - A variable that can change and that a closure or a clause uses from outside lives in a cell, an object with
//!   one field that its local owns like any other. Every call can change it, and so can code that has another
//!   local with the same cell. So nothing that is read from any cell is borrowed across a call, and nothing is
//!   lent to one: `a = sorted(a, fn(n) { a = a.push(0); n })` changes the cell while `sorted` still reads the array.
//! - A call that never comes back ends the way, except into the `Stopped` right after it.
//! - Inside `catch_panic`, a panic leaves the function with a stop signal (`panics.rs`): every value that can
//!   panic is checked by a `Stopped`, whose `Unwind` lets go of everything, as any way out does.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_mir::ends::{self, Ends, Panics};
use asterion_mir::ownership;
use asterion_mir::{Block, Function, LabelId, LocalId, Program, Statement, Value};
use asterion_span::Cores;

use crate::about::{self, About};
use crate::lent::{rows, walks};
use crate::live::Live;
use crate::output::{self, Backwards, Counts};
use crate::panics::{self, Deferred};
use crate::{classes, kept, takes};

/// How often a function is walked to find the locals that need a reference of their own. After that, all that could
/// borrow get one.
const ROUNDS: usize = 8;

/// Adds reference counts to every function of a program.
#[must_use]
pub fn add_counts(program: Program, cores: Cores) -> Program {
    add_counts_but(program, None, cores)
}

/// Adds reference counts, but for a mistake on purpose: the local at the position `borrowed` among all that need a
/// reference of their own, because what they borrow from goes or changes, does not get one. A test shows so that the
/// check of MIR finds each of them. Without a position, or if there are fewer, nothing is wrong.
#[must_use]
pub fn add_counts_but(mut program: Program, mut borrowed: Option<usize>, cores: Cores) -> Program {
    let panics = ends::panics(&program);
    cores.each(&mut program.functions, |function| match panics {
        Panics::EndProgram => {}
        Panics::EndCatch => panics::add_exits(function, Deferred::LeftOut),
        Panics::EndRequest => panics::add_exits(function, Deferred::Runs),
    });
    kept::until_blocks_end(&mut program, panics);
    classes::of_arguments(&mut program);
    takes::find(&mut program);
    if program.names.is_none() {
        cores.each(&mut program.functions, |function| {
            walks::leave_out(function);
            rows::leave_out(function);
        });
    }
    // A debugger shows the variables also where the program stops for good.
    let shown = if program.names.is_some() {
        Shown::AtTheEnd
    } else {
        Shown::Never
    };
    let ends = Ends::of(&program);
    if borrowed.is_some() {
        // The mistake counts the locals of one function after the other.
        for function in &mut program.functions {
            add_to_function(function, &ends, shown, &mut borrowed);
        }
    } else {
        cores.each(&mut program.functions, |function| {
            add_to_function(function, &ends, shown, &mut None);
        });
    }
    program
}

/// Whether something looks at the variables while a call runs that never comes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Never,
    AtTheEnd,
}

fn add_to_function(
    function: &mut Function,
    ends: &Ends,
    shown: Shown,
    borrowed: &mut Option<usize>,
) {
    let mut about = About::of(function);
    let mut left_out = None;
    let body = mem::take(&mut function.body);
    let mut round = 0;
    loop {
        let mut counter = Counter {
            about: &about,
            ends,
            shown,
            labels: Vec::new(),
            heads: BTreeMap::new(),
            conflicts: BTreeSet::new(),
            alone: BTreeSet::new(),
            checked: None,
        };
        let (Block(mut code), live) = counter.block(&body, Live::default());
        let mut conflicts = counter.conflicts;
        conflicts.append(&mut counter.alone);
        conflicts.retain(|local| Some(*local) != left_out);
        if conflicts.is_empty() {
            let unused = function
                .parameters
                .iter()
                .rev()
                .filter(|parameter| about.is_owner(**parameter) && !live.needs(**parameter));
            code.splice(0..0, unused.map(|parameter| Statement::Drop(*parameter)));
            function.body = Block(code);
            return;
        }
        round += 1;
        if round >= ROUNDS {
            conflicts = about.borrowers();
        }
        for local in conflicts {
            match borrowed {
                Some(0) => left_out = borrowed.take().map(|_| local),
                Some(before) => {
                    *before -= 1;
                    about.own(local);
                }
                None => about.own(local),
            }
        }
    }
}

/// A loop or block around the current statement.
struct Label {
    id: LabelId,
    /// What is needed after it.
    after: Live,
    /// What is needed at the start of its rounds, if it is a loop.
    head: Live,
}

/// A value whose stop signal the `Stopped` after it checks.
#[derive(Debug, Clone, Copy)]
struct Checked {
    local: LocalId,
}

/// The walk through one function, from its end to its start.
pub(crate) struct Counter<'function> {
    pub(crate) about: &'function About,
    /// The calls that never come back.
    ends: &'function Ends,
    shown: Shown,
    labels: Vec<Label>,
    /// What each loop needs at the start of its rounds, from the last time that it was walked.
    heads: BTreeMap<LabelId, Live>,
    /// The locals that borrow a value that goes or changes while they are needed.
    pub(crate) conflicts: BTreeSet<LocalId>,
    /// The borrowed locals that a call takes over while nobody else needs what they were read from. The call could change
    /// the value in its place if it was the only one that has it, so they need a reference of their own from the start.
    pub(crate) alone: BTreeSet<LocalId>,
    /// The value before the `Stopped` that was walked last.
    checked: Option<Checked>,
}

impl Counter<'_> {
    /// The block with counts, and what is needed before it, if `live` is needed after it.
    fn block(&mut self, Block(statements): &Block, mut live: Live) -> (Block, Live) {
        // Nothing runs after a statement that leaves the block.
        let end = statements.iter().position(output::leaves);
        let end = end.map_or(statements.len(), |position| position + 1);
        let statements = statements.get(..end).unwrap_or_default();
        let outer = self.checked.take();
        let mut output = Backwards::default();
        for (position, statement) in statements.iter().enumerate().rev() {
            if let Statement::Stopped { .. } = statement {
                let before = statements.get(..position).unwrap_or_default();
                self.stopped(statement, before, &mut live, &mut output);
            } else {
                self.statement(statement, &mut live, &mut output);
            }
        }
        self.checked = outer;
        (output.finish(), live)
    }

    fn statement(&mut self, statement: &Statement, live: &mut Live, output: &mut Backwards) {
        match statement {
            Statement::Let(local, value) => self.define(*local, value, live, output),
            Statement::Set(local, value) => self.set(*local, *value, live, output),
            Statement::SetGlobal(..) | Statement::Further(_) => {
                self.simple(statement, live, output);
            }
            Statement::SetField { object, .. } => {
                self.changes(*object, live);
                self.changes_cells(live);
                self.simple(statement, live, output);
            }
            Statement::Return(_) | Statement::Unwind { .. } | Statement::Panic(..) => {
                *live = Live::default();
                self.simple(statement, live, output);
            }
            Statement::If {
                condition,
                then,
                otherwise,
            } => {
                let mut done = self.branches(&[then, otherwise], live).into_iter();
                output.push(Statement::If {
                    condition: *condition,
                    then: done.next().unwrap_or_default(),
                    otherwise: done.next().unwrap_or_default(),
                });
            }
            Statement::Switch { value, cases } => {
                let cases: Vec<&Block> = cases.iter().collect();
                output.push(Statement::Switch {
                    value: *value,
                    cases: self.branches(&cases, live),
                });
            }
            Statement::Loop(label, body) => output.push(self.loop_statement(*label, body, live)),
            Statement::Labeled(label, body) => {
                output.push(self.labeled_statement(*label, body, live));
            }
            Statement::Break(label) | Statement::Continue(label) => {
                let is_break = matches!(statement, Statement::Break(_));
                let found = self.labels.iter().rev().find(|other| other.id == *label);
                let there = found.map(|label| if is_break { &label.after } else { &label.head });
                *live = there.cloned().unwrap_or_default();
                output.push(statement.clone());
            }
            Statement::Declare(local) => {
                live.remove(*local, self.about);
                output.push(statement.clone());
            }
            Statement::Stopped { .. } | Statement::Dup(_) | Statement::Drop(_) => {
                output.push(statement.clone());
            }
        }
    }

    fn labeled_statement(&mut self, label: LabelId, body: &Block, live: &mut Live) -> Statement {
        self.labels.push(Label {
            id: label,
            after: live.clone(),
            head: Live::default(),
        });
        let (body, before) = self.block(body, mem::take(live));
        self.labels.pop();
        *live = before;
        Statement::Labeled(label, body)
    }

    /// `Let`: the value reads or takes over its operands, and the local owns or borrows what it gives.
    fn define(&mut self, local: LocalId, value: &Value, live: &mut Live, output: &mut Backwards) {
        let checked = (self.checked)
            .take_if(|_| ownership::gives_signal(value))
            .filter(|checked| checked.local == local);
        let comes_back = !self.ends.never_returns(value);
        if !comes_back && checked.is_none() && self.shown == Shown::Never {
            *live = Live::default();
        }
        let is_needed = live.needs(local);
        let mut after = Vec::new();
        if self.about.is_owner(local) && comes_back && checked.is_none() {
            if let Value::Copy(from) = value
                && self.about.is_owner(*from)
                && !live.needs(*from)
            {
                // Nobody needs the other one any more.
                self.set(local, *from, live, output);
                output.push(Statement::Declare(local));
                return;
            }
            if !ownership::is_borrowed(value) {
                after.extend((!is_needed).then_some(Statement::Drop(local)));
            } else if is_needed {
                after.push(Statement::Dup(local));
            }
        }
        self.runs(local, value, live);
        // After a call that never comes back, no code lets go of anything.
        let is_followed = comes_back || checked.is_some();
        let statement = Statement::Let(local, value.clone());
        let mut counts = self.operands(&statement, Some(local), live);
        counts.after.splice(0..0, after);
        if !is_followed {
            counts.after.clear();
        }
        output.around(statement, counts);
    }

    /// `Set`: the local takes over the new value. It has let go of its old one already.
    fn set(&mut self, local: LocalId, value: LocalId, live: &mut Live, output: &mut Backwards) {
        self.changes(local, live);
        let is_needed = live.needs(local);
        let statement = Statement::Set(local, value);
        let mut counts = self.operands(&statement, Some(local), live);
        if self.about.is_owner(local) && !is_needed {
            counts.after.insert(0, Statement::Drop(local));
        }
        output.around(statement, counts);
    }

    /// A statement that only reads its operands or takes them over.
    fn simple(&mut self, statement: &Statement, live: &mut Live, output: &mut Backwards) {
        let mut counts = self.operands(statement, None, live);
        if output::leaves(statement) {
            // Nothing runs after it. What it gives back has a reference of its own by now.
            counts.before.append(&mut counts.after);
        }
        output.around(statement.clone(), counts);
    }

    /// What comes before and after a statement for the counts of what it reads and takes over. `live` is what is
    /// needed after it, and then what is needed before it. `given` is the local that it gives a value.
    fn operands(
        &mut self,
        statement: &Statement,
        given: Option<LocalId>,
        live: &mut Live,
    ) -> Counts {
        let taken = about::taken_by(statement);
        let lent = output::lent_by(statement);
        let mut before = Vec::new();
        let mut moved = BTreeSet::new();
        for (position, local) in taken.iter().enumerate() {
            if !self.about.is_counted(*local) {
                continue;
            }
            let again = taken.get(position + 1..).unwrap_or_default();
            let is_kept = !self.about.is_owner(*local)
                || live.is_read(*local)
                || lent.contains(local)
                || again.contains(local);
            if is_kept || self.is_lent_on(*local, &lent, live) {
                self.note_alone(*local, statement, live);
                before.push(Statement::Dup(*local));
            } else {
                moved.insert(*local);
            }
        }
        // Those that nobody needs after this, and those that only a borrowed one among them needed.
        let lenders = (taken.iter().chain(&lent)).flat_map(|local| self.about.lenders(*local));
        let last: BTreeSet<LocalId> = lent
            .iter()
            .copied()
            .chain(lenders)
            .filter(|local| self.about.is_owner(*local))
            .filter(|local| !live.needs(*local) && !moved.contains(local))
            .collect();
        if let Some(given) = given {
            live.remove(given, self.about);
        }
        for local in taken.iter().chain(&lent) {
            live.add(*local, self.about);
        }
        Counts {
            before,
            after: last.into_iter().rev().map(Statement::Drop).collect(),
        }
    }

    /// The blocks of an `if` or a `switch`, each of which lets go of what only the others need.
    fn branches(&mut self, blocks: &[&Block], live: &mut Live) -> Vec<Block> {
        let after = mem::take(live);
        let done = blocks.iter().map(|block| self.block(block, after.clone()));
        let done: Vec<(Block, Live)> = done.collect();
        for (_, before) in &done {
            live.join(before, self.about);
        }
        let done = done.into_iter();
        let done = done.map(|(block, before)| self.beginning(block, live, &before));
        done.collect()
    }

    /// A block that begins with letting go of what is there and what it does not need.
    fn beginning(&self, Block(mut statements): Block, there: &Live, needed: &Live) -> Block {
        let gone = there.owners_without(needed, self.about).into_iter();
        statements.splice(0..0, gone.map(Statement::Drop));
        Block(statements)
    }

    /// A loop, walked until what its rounds need at their start does not grow any more.
    fn loop_statement(&mut self, id: LabelId, body: &Block, live: &mut Live) -> Statement {
        let after = mem::take(live);
        let mut head = self.heads.remove(&id).unwrap_or_default();
        let alone = self.alone.clone();
        loop {
            // Only the last walk knows all that the next round needs.
            self.alone.clone_from(&alone);
            self.labels.push(Label {
                id,
                after: after.clone(),
                head: head.clone(),
            });
            let (done, before) = self.block(body, head.clone());
            self.labels.pop();
            let mut next = head.clone();
            next.join(&before, self.about);
            if next == head {
                self.heads.insert(id, head.clone());
                let done = self.beginning(done, &head, &before);
                *live = head;
                return Statement::Loop(id, done);
            }
            head = next;
        }
    }

    /// The local of the last value that gives a stop signal, and whether the call comes back.
    fn given_by(&self, before: &[Statement]) -> Option<(LocalId, bool)> {
        before.iter().rev().find_map(|statement| {
            if let Statement::Let(local, value) = statement
                && ownership::gives_signal(value)
            {
                Some((*local, !self.ends.never_returns(value)))
            } else {
                None
            }
        })
    }

    /// The code of a `Stopped`, if `live` is needed after it.
    fn stopped_code(&mut self, then: &Block, live: &Live) -> (Block, Live) {
        let alone = self.alone.clone();
        let (counted, stopped) = self.block(then, live.clone());
        if then.0.last().is_some_and(output::leaves) {
            return (counted, stopped);
        }
        // It goes on with the same code, so what only it needs is let go of there, for both.
        let mut both = live.clone();
        for only in stopped.owners_without(live, self.about) {
            both.add(only, self.about);
        }
        self.alone = alone;
        self.block(then, both)
    }

    /// `Stopped`, after the value in `before` whose stop signal it checks.
    fn stopped(
        &mut self,
        statement: &Statement,
        before: &[Statement],
        live: &mut Live,
        output: &mut Backwards,
    ) {
        let Statement::Stopped {
            value,
            signal,
            then,
        } = statement
        else {
            return;
        };
        let given = self.given_by(before);
        let (then, mut stopped) = self.stopped_code(then, live);
        let mut after = match given {
            Some((_, false)) => Live::default(),
            Some((_, true)) | None => mem::take(live),
        };
        if let Some((local, comes_back)) = given {
            self.checked = Some(Checked { local });
            if comes_back && self.about.is_owner(local) && !after.needs(local) {
                output.push(Statement::Drop(local));
            }
            let gone = stopped.owners_without(&after, self.about).into_iter().rev();
            let gone = gone.filter(|gone| comes_back && *gone != local);
            for gone in gone {
                output.push(Statement::Drop(gone));
            }
            // It has no value there.
            stopped.remove(local, self.about);
        }
        let there = {
            let mut there = after.clone();
            if let Some((local, _)) = given {
                there.remove(local, self.about);
            }
            there
        };
        let then = self.beginning(then, &there, &stopped);
        after.join(&stopped, self.about);
        *live = after;
        output.push(Statement::Stopped {
            value: *value,
            signal: *signal,
            then,
        });
    }
}
