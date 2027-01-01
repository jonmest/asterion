//! What the code after `resume` needs of the clause before it: the locals that it reads and that it did not give a
//! value itself on the way there.

use std::collections::{BTreeMap, BTreeSet};

use asterion_abi::Returns;
use asterion_mir::blocks;
use asterion_mir::{Block, Class, LabelId, Local, LocalId, Statement, Value};

/// What the rest of a clause needs.
#[derive(Debug)]
pub(super) struct Needs {
    /// The locals whose value it needs, those first that say what others hold.
    pub(super) read: Vec<LocalId>,
    /// The locals that it gives a value with `Set`.
    pub(super) changed: BTreeSet<LocalId>,
    /// Those of them that the clause declared, and whose value the rest does not need.
    pub(super) declared: Vec<LocalId>,
}

impl Needs {
    /// What `code` needs, which has the locals of a clause and gets `given`.
    pub(super) fn of(code: &Block, locals: &[Local], given: &[LocalId]) -> Self {
        let mut walk = Walk {
            locals,
            given: Some(given.iter().copied().collect()),
            left: BTreeMap::new(),
            types: BTreeSet::new(),
            read: BTreeSet::new(),
            changed: BTreeSet::new(),
            own: BTreeSet::new(),
        };
        walk.block(code);
        walk.given = None;
        for local in walk.read.clone() {
            walk.class_of(local);
        }
        let Walk {
            mut types,
            mut read,
            changed,
            own,
            ..
        } = walk;
        types.retain(|local| !own.contains(local));
        read.retain(|local| !types.contains(local) && !own.contains(local));
        let missing = changed.iter().copied();
        let missing = missing.filter(|local| {
            !own.contains(local) && !read.contains(local) && !types.contains(local)
        });
        Self {
            declared: missing.collect(),
            read: types.into_iter().chain(read).collect(),
            changed,
        }
    }
}

/// The locals that have a value at a place, or `None` where the code never comes.
type Given = Option<BTreeSet<LocalId>>;

struct Walk<'code> {
    locals: &'code [Local],
    given: Given,
    /// What has a value where a `Break` leaves the block with a label.
    left: BTreeMap<LabelId, Given>,
    /// The words that are needed because they say what other locals hold.
    types: BTreeSet<LocalId>,
    read: BTreeSet<LocalId>,
    changed: BTreeSet<LocalId>,
    /// The locals that begin here, so that the clause cannot have given it to them before. Where one is
    /// read without that, the way there ends in a call that never comes back.
    own: BTreeSet<LocalId>,
}

impl Walk<'_> {
    fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.statement(statement);
        }
    }

    fn reads(&mut self, locals: &[LocalId]) {
        for local in locals {
            if self
                .given
                .as_ref()
                .is_some_and(|given| !given.contains(local))
            {
                self.read.insert(*local);
            }
        }
    }

    fn gives(&mut self, local: LocalId) {
        self.class_of(local);
        if let Some(given) = &mut self.given {
            given.insert(local);
        }
    }

    /// The class of a local can be in another one, which is needed as well then.
    fn class_of(&mut self, LocalId(local): LocalId) {
        let place = usize::try_from(local).ok();
        if let Some(local) = place.and_then(|place| self.locals.get(place))
            && let Class::Unknown { types, .. } = local.class
            && !self
                .given
                .as_ref()
                .is_some_and(|given| given.contains(&types))
        {
            self.types.insert(types);
        }
    }

    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::Let(local, value) => {
                self.reads(&blocks::locals_read(value));
                self.own.insert(*local);
                self.gives(*local);
                if let Value::Runtime(function, _) = value
                    && function.returns() == Returns::Panic
                {
                    self.given = None;
                }
            }
            Statement::Declare(local) => {
                self.class_of(*local);
                self.own.insert(*local);
            }
            Statement::Set(local, value) => {
                self.reads(&[*value]);
                self.changed.insert(*local);
                self.gives(*local);
            }
            Statement::Stopped {
                value,
                signal,
                then,
            } => {
                let before = self.given.clone();
                self.own.extend([*value, *signal]);
                self.gives(*value);
                self.gives(*signal);
                self.block(then);
                self.given = both(before, self.given.take());
            }
            Statement::If { .. } | Statement::Switch { .. } => {
                self.reads(&blocks::locals_of(statement));
                self.branches(statement);
            }
            Statement::Labeled(label, block) => {
                self.block(block);
                let left = self.left.remove(label).flatten();
                self.given = both(self.given.take(), left);
            }
            Statement::Loop(label, block) => {
                self.block(block);
                self.given = self.left.remove(label).flatten();
            }
            Statement::Break(label) => {
                let before = self.left.remove(label).flatten();
                self.left.insert(*label, both(before, self.given.take()));
            }
            Statement::Continue(_) => self.given = None,
            Statement::Return(_) | Statement::Unwind { .. } | Statement::Panic(..) => {
                self.reads(&blocks::locals_of(statement));
                self.given = None;
            }
            Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Further(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => self.reads(&blocks::locals_of(statement)),
        }
    }

    fn branches(&mut self, statement: &Statement) {
        let before = self.given.take();
        let mut after = None;
        for block in blocks::inner_blocks(statement) {
            self.given.clone_from(&before);
            self.block(block);
            after = both(after, self.given.take());
        }
        self.given = after;
    }
}

/// What has a value after either of two ways.
fn both(one: Given, other: Given) -> Given {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.intersection(&other).copied().collect()),
        (one, other) => one.or(other),
    }
}
