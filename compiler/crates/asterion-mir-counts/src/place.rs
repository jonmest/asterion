//! What a local owns at each `new` of a function (ARC-14).
//!
//! The reuse pass only changes an old object in place where the old local owns a reference on
//! every way that reaches the new object, and where no borrowed read from it is used after the
//! point of reuse. This follows the blocks, branches, and loops like the check of MIR follows
//! them, but without reporting mistakes: the counts were checked before this pass.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_mir::Value;
use asterion_mir::blocks;
use asterion_mir::ends::Ends;
use asterion_mir::ownership;
use asterion_mir::{Block, Function, Homes, LabelId, LocalId, Shared, Statement};

use crate::held::{self, Held};
use crate::reads::{self, Reads};
use crate::reuse::Definition;

const ROUNDS: usize = 12;

/// Whether the walk records what it finds.
#[derive(Debug, Clone, Copy)]
enum Mode {
    Record,
    Skip,
}

pub(crate) struct Uses {
    /// What each local holds before each `new` statement, by its position.
    held_at: BTreeMap<u32, Shared<Held>>,
    /// The reads and borrowed reads of the function.
    reads: Reads,
}

impl Uses {
    /// Finds the ownership at every `new` and the borrowed reads of a function.
    pub(crate) fn of(
        function: &Function,
        ends: &Ends,
        definitions: &BTreeMap<LocalId, Definition>,
        set_targets: &BTreeSet<LocalId>,
    ) -> Uses {
        let reads = reads::scan(&function.body, &function.locals, definitions, set_targets);
        let mut flow = FlowWalker {
            function,
            ends,
            next: 0,
            last_call: None,
            ending: false,
            frames: Vec::new(),
            homes: Homes::of(function),
            around: Vec::new(),
            held_at: BTreeMap::new(),
        };
        let initial = Some(initial_slots(function));
        flow.block(&function.body, initial, Mode::Record);
        Uses {
            held_at: flow.held_at,
            reads,
        }
    }

    /// Whether `local` owns a reference at the statement at `position` on every way there.
    pub(crate) fn owns(&self, position: u32, local: LocalId) -> bool {
        let held = self.held_at.get(&position);
        let slot = usize::try_from(local.0).ok();
        let held = held.zip(slot).and_then(|(held, slot)| held.get(slot));
        held.is_some_and(|held| held.owned())
    }

    /// Whether a borrowed read from `old` is used after `position` on some way, or anywhere in a
    /// loop that contains `position`.
    pub(crate) fn borrowed_used_after(&self, old: LocalId, position: u32) -> bool {
        self.reads.borrowed.iter().any(|borrowed| {
            borrowed.ancestors.contains(&old)
                && self
                    .reads
                    .positions
                    .get(&borrowed.local)
                    .is_some_and(|positions| {
                        positions
                            .iter()
                            .any(|at| *at >= position || self.same_loop(position, *at))
                    })
        })
    }

    fn same_loop(&self, one: u32, other: u32) -> bool {
        self.reads.loops.iter().any(|range| {
            one >= range.start && one <= range.end && other >= range.start && other <= range.end
        })
    }
}

/// What holds on the ways that reach a statement, or `None` if no way reaches it.
type Flow = Option<Shared<Held>>;

fn initial_slots(function: &Function) -> Shared<Held> {
    let mut slots = Shared::default();
    slots.grow(function.locals.len(), &Held::Nothing);
    for parameter in &function.parameters {
        if let Ok(position) = usize::try_from(parameter.0)
            && let Some(slot) = slots.get_mut(position)
        {
            *slot = Held::Borrowed;
        }
    }
    slots
}

fn join(one: Flow, other: Flow) -> Flow {
    let (one, other) = match (one, other) {
        (None, flow) | (flow, None) => return flow,
        (Some(one), Some(other)) => (one, other),
    };
    let mut out = one.clone();
    for position in one.differences(&other) {
        if let Some(slot) = out.get_mut(position) {
            *slot = Held::Mixed;
        }
    }
    Some(out)
}

/// A block around the current statement that some locals are at home in.
struct Home {
    locals: Vec<LocalId>,
    /// What held at its start.
    start: Flow,
}

impl Home {
    /// Forgets what a way that leaves the block did to these locals, which had no value before.
    fn leave(&self, flow: &mut Flow) {
        let (Some(slots), Some(start)) = (flow, &self.start) else {
            return;
        };
        let positions = self.locals.iter().filter_map(|local| {
            let position = usize::try_from(local.0).ok()?;
            let is_new = start.get(position) == Some(&Held::Nothing);
            let is_owner = slots.get(position).is_some_and(|held| held.owned());
            (is_new && !is_owner).then_some(position)
        });
        let positions: Vec<usize> = positions.collect();
        slots.take_back(positions, start);
    }
}

struct Frame {
    label: LabelId,
    /// How many blocks are around it.
    outside: usize,
    breaks: Flow,
    continues: Flow,
}

struct FlowWalker<'function> {
    function: &'function Function,
    ends: &'function Ends,
    next: u32,
    last_call: Option<LocalId>,
    ending: bool,
    frames: Vec<Frame>,
    /// Where the locals of the function are at home.
    homes: Homes,
    /// The blocks around the current statement, the innermost last.
    around: Vec<Home>,
    held_at: BTreeMap<u32, Shared<Held>>,
}

impl FlowWalker<'_> {
    fn block(&mut self, block: &Block, mut flow: Flow, mode: Mode) -> Flow {
        self.around.push(Home {
            locals: self.homes.in_block(block).to_vec(),
            start: flow.clone(),
        });
        for statement in &block.0 {
            let position = self.next;
            self.next = self.next.saturating_add(1);
            flow = self.statement(statement, flow, position, mode);
        }
        let home = self.around.pop();
        if mem::take(&mut self.ending) {
            return None;
        }
        if let Some(home) = home {
            home.leave(&mut flow);
        }
        flow
    }

    fn statement(&mut self, statement: &Statement, flow: Flow, position: u32, mode: Mode) -> Flow {
        if !matches!(statement, Statement::Stopped { .. }) && mem::take(&mut self.ending) {
            return self.skip(statement, None);
        }
        self.record_new(statement, &flow, position, mode);
        match statement {
            Statement::If {
                then, otherwise, ..
            } => self.if_statement(then, otherwise, flow, mode),
            Statement::Switch { cases, .. } => self.switch_statement(cases, &flow, mode),
            Statement::Labeled(label, body) => self.labeled(*label, body, &flow, mode),
            Statement::Loop(label, body) => self.loop_statement(*label, body, flow),
            Statement::Break(label) | Statement::Continue(label) => {
                self.leave(statement, *label, flow);
                None
            }
            Statement::Stopped {
                value,
                signal,
                then,
            } => self.stopped([*value, *signal], then, flow, mode),
            Statement::Return(_) | Statement::Unwind { .. } | Statement::Panic(_) => None,
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => self.simple(statement, flow),
        }
    }

    /// Records what each local holds before a `new` statement.
    fn record_new(&mut self, statement: &Statement, flow: &Flow, position: u32, mode: Mode) {
        let Mode::Record = mode else {
            return;
        };
        if !matches!(statement, Statement::Let(_, Value::New { .. })) {
            return;
        }
        let Some(flow) = flow else {
            return;
        };
        self.held_at.insert(position, flow.clone());
    }

    fn if_statement(&mut self, then: &Block, otherwise: &Block, flow: Flow, mode: Mode) -> Flow {
        let left = self.block(then, flow.clone(), mode);
        let right = self.block(otherwise, flow, mode);
        join(left, right)
    }

    fn switch_statement(&mut self, cases: &[Block], flow: &Flow, mode: Mode) -> Flow {
        let mut after: Flow = None;
        for case in cases {
            after = join(after, self.block(case, flow.clone(), mode));
        }
        after
    }

    fn simple(&mut self, statement: &Statement, flow: Flow) -> Flow {
        let mut flow = flow?;
        match statement {
            Statement::Let(local, value) => self.define(*local, value, Some(flow)),
            Statement::Declare(local) => {
                held::give(&mut flow, self.function, *local, Held::Nothing);
                Some(flow)
            }
            Statement::Set(local, value) => {
                held::hand_over(&mut flow, self.function, *value);
                let held = held::new_value(self.function, *local);
                held::give(&mut flow, self.function, *local, held);
                Some(flow)
            }
            Statement::SetGlobal(_, value) | Statement::SetField { value, .. } => {
                held::hand_over(&mut flow, self.function, *value);
                Some(flow)
            }
            Statement::Dup(local) => {
                held::dup(&mut flow, self.function, *local);
                Some(flow)
            }
            Statement::Drop(local) => {
                held::drop_local(&mut flow, self.function, *local);
                Some(flow)
            }
            Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Stopped { .. }
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(_) => Some(flow),
        }
    }

    /// Walks a statement whose way is not reached, to keep the numbering of statements.
    fn skip(&mut self, statement: &Statement, flow: Flow) -> Flow {
        match statement {
            Statement::If {
                then, otherwise, ..
            } => {
                self.skip_block(then);
                self.skip_block(otherwise);
            }
            Statement::Switch { cases, .. } => {
                for case in cases {
                    self.skip_block(case);
                }
            }
            Statement::Loop(_, body) => self.skip_block(body),
            Statement::Labeled(_, body) | Statement::Stopped { then: body, .. } => {
                self.skip_block(body);
            }
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
        flow
    }

    fn skip_block(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.next = self.next.saturating_add(1);
            self.skip(statement, None);
        }
    }

    fn define(&mut self, local: LocalId, value: &Value, flow: Flow) -> Flow {
        let mut flow = flow?;
        let taken = ownership::taken_over(value);
        for operand in blocks::locals_read(value) {
            if taken.contains(&operand) {
                held::hand_over(&mut flow, self.function, operand);
            }
        }
        if self.ends.never_returns(value) {
            self.ending = true;
            if ownership::gives_signal(value) {
                self.last_call = Some(local);
            }
            return Some(flow);
        }
        let held = if ownership::is_borrowed(value) {
            Held::Borrowed
        } else {
            held::new_value(self.function, local)
        };
        held::give(&mut flow, self.function, local, held);
        if ownership::gives_signal(value) {
            self.last_call = Some(local);
        }
        Some(flow)
    }

    fn stopped(&mut self, given: [LocalId; 2], then: &Block, flow: Flow, mode: Mode) -> Flow {
        let ending = mem::take(&mut self.ending);
        let before = if ending { None } else { flow.clone() };
        let mut stopped = flow;
        if let Some(call) = self.last_call.take()
            && let Some(flow) = &mut stopped
        {
            held::give(flow, self.function, call, Held::Nothing);
        }
        if let Some(flow) = &mut stopped {
            for local in given {
                let held = held::new_value(self.function, local);
                held::give(flow, self.function, local, held);
            }
        }
        let after = self.block(then, stopped, mode);
        join(before, after)
    }

    fn labeled(&mut self, label: LabelId, body: &Block, flow: &Flow, mode: Mode) -> Flow {
        self.frames.push(Frame {
            label,
            outside: self.around.len(),
            breaks: None,
            continues: None,
        });
        let normal = self.block(body, flow.clone(), mode);
        let breaks = self.frames.pop().and_then(|frame| frame.breaks);
        join(normal, breaks)
    }

    fn leave(&mut self, statement: &Statement, label: LabelId, mut flow: Flow) {
        let found = self.frames.iter().rposition(|frame| frame.label == label);
        let Some(frame) = found.and_then(|position| self.frames.get_mut(position)) else {
            return;
        };
        for home in self.around.iter().skip(frame.outside).rev() {
            home.leave(&mut flow);
        }
        if matches!(statement, Statement::Continue(_)) {
            frame.continues = join(frame.continues.take(), flow);
        } else {
            frame.breaks = join(frame.breaks.take(), flow);
        }
    }

    fn loop_statement(&mut self, label: LabelId, body: &Block, flow: Flow) -> Flow {
        let body_start = self.next;
        let count = count_statements(body);
        let entry = flow;
        let mut head = entry.clone();
        let mut breaks = None;
        let mut settled = false;
        for _ in 0..ROUNDS {
            self.next = body_start;
            self.frames.push(Frame {
                label,
                outside: self.around.len(),
                breaks: None,
                continues: None,
            });
            let fallen = self.block(body, head.clone(), Mode::Skip);
            let frame = self.frames.pop();
            let (one_breaks, continues) =
                frame.map_or((None, None), |frame| (frame.breaks, frame.continues));
            let again = join(fallen, continues);
            let next = join(entry.clone(), again);
            breaks = one_breaks;
            if next == head {
                settled = true;
                break;
            }
            head = next;
        }
        self.next = body_start.saturating_add(count);
        if settled { breaks } else { None }
    }
}

fn count_statements(Block(statements): &Block) -> u32 {
    let mut count = 0u32;
    for statement in statements {
        count = count.saturating_add(1);
        for inner in blocks::inner_blocks(statement) {
            count = count.saturating_add(count_statements(inner));
        }
    }
    count
}
