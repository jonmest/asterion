//! What the code of a function does with each of its locals, and which of them only borrow their value.
//!
//! A local that is read from another one (`Field`, `Element`, or `Copy`) can borrow the value from it: then no
//! count changes, and the other one keeps its value for as long as the reader is read. It gets a reference of
//! its own if somebody takes the value over, so that the other one can let go early and the value has one owner,
//! or if the other one changes while the reader is still needed, which the walk in `counts.rs` finds.
//!
//! In a loop, the other one often cannot let go early: `for route in routes` needs the array for the next round. Then the
//! reader borrows also if somebody takes its value over, and gets its reference right there. So a loop that keeps one
//! item of a thousand counts once and not a thousand times.

use std::collections::BTreeSet;
use std::iter;

use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{Block, Class, Function, Holds, LocalId, Statement, Value};

/// Where a local got its value from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// It is new, or nobody follows where it comes from.
    New,
    /// It is read from this local.
    Local(LocalId),
    /// It is read from something that stays longer than the function runs.
    Outside,
}

/// What is known of a local.
#[derive(Debug, Clone, Copy)]
struct Role {
    class: Class,
    holds: Holds,
    source: Source,
    /// How many statements give it a value.
    given: u32,
    /// Whether something takes its value over.
    is_taken: bool,
    /// How many loops are around the statement that gives it its value. A parameter has none.
    loops: u32,
    reference: Reference,
}

/// What is decided about the reference of a local.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reference {
    /// Its source says it.
    Open,
    /// It is a parameter that the caller keeps its reference for.
    Lent,
    /// It needs one of its own, whatever its source is.
    Own,
}

/// The locals of a function.
#[derive(Debug)]
pub(crate) struct About {
    roles: Vec<Role>,
}

impl About {
    pub(crate) fn of(function: &Function) -> Self {
        let roles = function.locals.iter().map(|local| Role {
            class: local.class,
            holds: local.holds,
            source: Source::New,
            given: 0,
            is_taken: false,
            loops: 0,
            reference: Reference::Open,
        });
        let mut about = Self {
            roles: roles.collect(),
        };
        for (position, parameter) in function.parameters.iter().enumerate() {
            if let Some(role) = about.role_mut(*parameter)
                && !function.taken.has(position)
            {
                role.reference = Reference::Lent;
            }
        }
        about.scan(&function.body, 0);
        about
    }

    fn scan(&mut self, Block(statements): &Block, loops: u32) {
        for statement in statements {
            self.note(statement, loops);
            let is_loop = matches!(statement, Statement::Loop(..));
            for inner in blocks::inner_blocks(statement) {
                self.scan(inner, loops.saturating_add(is_loop.into()));
            }
        }
    }

    fn note(&mut self, statement: &Statement, loops: u32) {
        for local in taken_by(statement) {
            if let Some(role) = self.role_mut(local) {
                role.is_taken = true;
            }
        }
        if let Statement::Let(local, _) | Statement::Set(local, _) | Statement::Declare(local) =
            statement
        {
            let source = match statement {
                Statement::Let(_, value) => self.source_of(value),
                Statement::Declare(_)
                | Statement::Set(..)
                | Statement::SetGlobal(..)
                | Statement::Further(_)
                | Statement::If { .. }
                | Statement::Switch { .. }
                | Statement::Loop(..)
                | Statement::Labeled(..)
                | Statement::Break(_)
                | Statement::Continue(_)
                | Statement::Return(_)
                | Statement::Stopped { .. }
                | Statement::Unwind { .. }
                | Statement::SetField { .. }
                | Statement::TrySet { .. }
                | Statement::TryPush { .. }
                | Statement::Panic(..)
                | Statement::Dup(_)
                | Statement::Drop(_) => Source::New,
            };
            if let Some(role) = self.role_mut(*local) {
                role.given = role.given.saturating_add(1);
                role.loops = loops;
                role.source = source;
            }
        }
        if let Statement::TrySet {
            changed, result, ..
        }
        | Statement::TryPush {
            changed, result, ..
        } = statement
        {
            for local in [*changed, *result] {
                if let Some(role) = self.role_mut(local) {
                    role.given = role.given.saturating_add(1);
                    role.loops = loops;
                    role.source = Source::New;
                }
            }
        }
    }

    fn source_of(&self, value: &Value) -> Source {
        if let Value::Global(_) = value {
            return Source::Outside;
        }
        match ownership::read_from(value) {
            Some(base) if self.is_counted(base) => Source::Local(base),
            // The caller keeps what a number stands for, such as the handlers.
            Some(_) => Source::Outside,
            None => Source::New,
        }
    }

    fn role(&self, LocalId(local): LocalId) -> Option<&Role> {
        self.roles.get(usize::try_from(local).ok()?)
    }

    fn role_mut(&mut self, LocalId(local): LocalId) -> Option<&mut Role> {
        self.roles.get_mut(usize::try_from(local).ok()?)
    }

    /// Whether the values of a local can be objects.
    pub(crate) fn is_counted(&self, local: LocalId) -> bool {
        self.role(local).is_some_and(|role| role.class.is_counted())
    }

    /// Whether a local has no reference of its own: a parameter that the caller keeps, or one that is read from
    /// somewhere else.
    pub(crate) fn is_borrowed(&self, local: LocalId) -> bool {
        self.role(local).is_some_and(|role| match role.reference {
            Reference::Lent => true,
            Reference::Own => false,
            Reference::Open => {
                let is_read = role.source != Source::New && role.given == 1;
                is_read && !(role.is_taken && self.may_go(role.source, role.loops))
            }
        })
    }

    /// Whether what a local was read from can let go of its value while the local has it. It cannot before the function ends,
    /// or if the local is read inside of more loops, which read from it again in the next round. `loops` is how many are
    /// around the read.
    fn may_go(&self, mut source: Source, loops: u32) -> bool {
        while let Source::Local(local) = source {
            let Some(role) = self.role(local) else {
                return true;
            };
            match role.reference {
                Reference::Lent => return false,
                Reference::Own => return role.given != 1 || role.loops >= loops,
                Reference::Open if role.source == Source::New || role.given != 1 => {
                    return role.given > 1 || role.loops >= loops;
                }
                Reference::Open => {}
            }
            source = role.source;
        }
        false
    }

    /// Whether a local owns the reference to its value.
    pub(crate) fn is_owner(&self, local: LocalId) -> bool {
        self.is_counted(local) && !self.is_borrowed(local)
    }

    /// Gives a local a reference of its own.
    pub(crate) fn own(&mut self, local: LocalId) {
        if let Some(role) = self.role_mut(local)
            && role.reference == Reference::Open
        {
            role.reference = Reference::Own;
        }
    }

    /// The locals that a borrowed local needs to keep their values: that which it is read from, what that one is
    /// read from if it is borrowed too, and so on.
    pub(crate) fn lenders(&self, local: LocalId) -> impl Iterator<Item = LocalId> {
        let mut next = self.lender(local);
        iter::from_fn(move || {
            let found = next?;
            next = self.lender(found);
            Some(found)
        })
    }

    fn lender(&self, local: LocalId) -> Option<LocalId> {
        let role = self.role(local)?;
        match role.source {
            // A number that was read is a copy.
            Source::Local(source)
                if role.class.is_counted()
                    && role.reference == Reference::Open
                    && self.is_borrowed(local) =>
            {
                Some(source)
            }
            Source::Local(_) | Source::New | Source::Outside => None,
        }
    }

    /// If a borrowed local is read from a cell, or from something in one, which any call can change: the local that was
    /// read from the cell itself.
    pub(crate) fn read_from_cell(&self, local: LocalId) -> Option<LocalId> {
        let is_cell = |role: &Role| role.holds == Holds::Cell;
        self.first_reader(local, |lender| self.role(lender).is_some_and(is_cell))
    }

    /// If a borrowed local needs `lender`: itself, or the local between them that was read from `lender`.
    pub(crate) fn read_from(&self, local: LocalId, lender: LocalId) -> Option<LocalId> {
        self.first_reader(local, |other| other == lender)
    }

    /// The local on the way from a borrowed one to what it needs that was read right from the one that `is_lender`
    /// finds. With a reference of its own, it keeps everything that is read from it.
    fn first_reader(&self, local: LocalId, is_lender: impl Fn(LocalId) -> bool) -> Option<LocalId> {
        let mut reader = local;
        for lender in self.lenders(local) {
            if is_lender(lender) {
                return Some(reader);
            }
            reader = lender;
        }
        None
    }

    /// The borrowed locals of the function that need others.
    pub(crate) fn borrowers(&self) -> BTreeSet<LocalId> {
        let all = (0..self.roles.len()).filter_map(|local| u32::try_from(local).ok());
        let all = all.map(LocalId);
        all.filter(|local| self.lender(*local).is_some()).collect()
    }
}

/// The locals whose values a statement takes over, once for each time, in their order.
pub(crate) fn taken_by(statement: &Statement) -> Vec<LocalId> {
    match statement {
        Statement::Let(_, value) => ownership::taken_over(value),
        Statement::Set(_, value)
        | Statement::SetGlobal(_, value)
        | Statement::SetField { value, .. }
        | Statement::Return(value)
        | Statement::Unwind { value, .. }
        | Statement::Panic(value, _) => vec![*value],
        Statement::Further(values) => values.clone(),
        Statement::TrySet { array, .. } | Statement::TryPush { array, .. } => vec![*array],
        Statement::Declare(_)
        | Statement::If { .. }
        | Statement::Switch { .. }
        | Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Stopped { .. }
        | Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Dup(_)
        | Statement::Drop(_) => Vec::new(),
    }
}
