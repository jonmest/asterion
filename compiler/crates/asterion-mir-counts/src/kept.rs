//! In a program for a debugger, keeps the value of each variable that it shows until the block of the variable
//! ends (PRG-76). A read of the variable there, which nobody uses, is all that this needs: a value stays for as
//! long as something reads it (`counts.rs`). Where a panic ends the program, the reads come after it, so that all
//! variables still have their values when the debugger stops there.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_abi::RuntimeFunction;
use asterion_mir::ends::Panics;
use asterion_mir::{
    Block, Class, Function, FunctionId, Holds, LabelId, Local, LocalId, Program, SiteId, Statement,
    Value,
};

/// Adds the reads to each function whose variables a debugger shows.
pub(crate) fn until_blocks_end(program: &mut Program, panics: Panics) {
    let Some(names) = &program.names else {
        return;
    };
    for (id, function) in (0..).map(FunctionId).zip(&mut program.functions) {
        let shown = names.variables_of(id);
        let body = mem::take(&mut function.body);
        let mut keeper = Keeper {
            function,
            panics,
            shown,
            scopes: Vec::new(),
            labels: BTreeMap::new(),
        };
        let (body, _) = keeper.block(body, Some(BTreeSet::new()));
        function.body = body;
    }
}

/// The variables that surely have a value, or `None` where no way reaches.
type Known = Option<BTreeSet<LocalId>>;

/// A loop or block that a `Break` can leave.
struct Label {
    /// How many blocks are around it.
    outside: usize,
    /// What has a value on all ways out of it so far.
    after: Known,
}

struct Keeper<'function> {
    function: &'function mut Function,
    panics: Panics,
    shown: BTreeSet<LocalId>,
    /// For each block around the current statement, the variables that it defines.
    scopes: Vec<Vec<LocalId>>,
    labels: BTreeMap<LabelId, Label>,
}

impl Keeper<'_> {
    fn block(&mut self, Block(statements): Block, mut known: Known) -> (Block, Known) {
        self.scopes.push(Vec::new());
        let mut output = Vec::new();
        for statement in statements {
            self.statement(statement, &mut known, &mut output);
        }
        self.read_from(self.scopes.len().saturating_sub(1), &known, &mut output);
        for local in self.scopes.pop().unwrap_or_default() {
            if let Some(known) = &mut known {
                known.remove(&local);
            }
        }
        (Block(output), known)
    }

    fn statement(&mut self, statement: Statement, known: &mut Known, output: &mut Vec<Statement>) {
        match statement {
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::TrySet { .. }
            | Statement::TryPush { .. } => {
                self.give(&statement, known);
                output.push(statement);
            }
            Statement::If {
                condition,
                then,
                otherwise,
            } => {
                let mut done = self.branches(vec![then, otherwise], known).into_iter();
                output.push(Statement::If {
                    condition,
                    then: done.next().unwrap_or_default(),
                    otherwise: done.next().unwrap_or_default(),
                });
            }
            Statement::Switch { value, cases } => {
                let cases = self.branches(cases, known);
                output.push(Statement::Switch { value, cases });
            }
            statement @ Statement::Stopped { .. } => self.stopped(statement, known, output),
            Statement::Loop(label, body) => {
                let (body, after) = self.labeled(label, body, known.take());
                *known = after;
                output.push(Statement::Loop(label, body));
            }
            Statement::Labeled(label, body) => {
                self.start(label);
                let (body, fallen) = self.block(body, known.take());
                let after = self.labels.remove(&label).and_then(|label| label.after);
                *known = meet(fallen, after);
                output.push(Statement::Labeled(label, body));
            }
            Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(..) => {
                self.leave(&statement, known, output);
                *known = None;
                output.push(statement);
            }
            Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::SetField { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => output.push(statement),
        }
    }

    fn stopped(&mut self, statement: Statement, known: &Known, output: &mut Vec<Statement>) {
        // Nothing that has no value yet gets one there.
        if let Statement::Stopped {
            value,
            signal,
            then,
        } = statement
        {
            let (then, _) = self.block(then, known.clone());
            output.push(Statement::Stopped {
                value,
                signal,
                then,
            });
        }
    }

    /// A local is there from now on, or gets a value.
    fn give(&mut self, statement: &Statement, known: &mut Known) {
        let given = match statement {
            Statement::Let(local, _) | Statement::Set(local, _) | Statement::Declare(local) => {
                vec![*local]
            }
            Statement::TrySet {
                changed, result, ..
            }
            | Statement::TryPush {
                changed, result, ..
            } => vec![*changed, *result],
            Statement::SetGlobal(..)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Further(_)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::SetField { .. }
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => Vec::new(),
        };
        for local in given {
            let is_defined = matches!(
                statement,
                Statement::Let(..)
                    | Statement::Declare(_)
                    | Statement::TrySet { .. }
                    | Statement::TryPush { .. }
            );
            if is_defined
                && self.shown.contains(&local)
                && let Some(scope) = self.scopes.last_mut()
            {
                scope.push(local);
            }
            let is_known = matches!(
                statement,
                Statement::Let(..)
                    | Statement::Set(..)
                    | Statement::TrySet { .. }
                    | Statement::TryPush { .. }
            );
            if is_known && let Some(known) = known {
                known.insert(local);
            }
        }
    }

    /// Reads what a way out leaves.
    fn leave(&mut self, statement: &Statement, known: &Known, output: &mut Vec<Statement>) {
        if let Statement::Break(label) | Statement::Continue(label) = statement {
            let outside = self.labels.get(label).map_or(0, |label| label.outside);
            self.read_from(outside, known, output);
        }
        if let Statement::Break(label) = statement
            && let Some(label) = self.labels.get_mut(label)
        {
            label.after = meet(label.after.take(), known.clone());
        }
        if let Statement::Return(_) | Statement::Unwind { .. } = statement {
            self.read_from(0, known, output);
        }
        if let Statement::Panic(message, site) = statement
            && self.panics == Panics::EndProgram
        {
            let value = Value::Runtime(RuntimeFunction::Panic, vec![*message]);
            if let Some(ended) = self.number("ended", *site) {
                output.push(Statement::Let(ended, value));
            }
            self.read_from(0, known, output);
        }
    }

    fn start(&mut self, label: LabelId) {
        let outside = self.scopes.len();
        let after = None;
        self.labels.insert(label, Label { outside, after });
    }

    /// A loop, whose end is reached only by `Break`.
    fn labeled(&mut self, label: LabelId, body: Block, known: Known) -> (Block, Known) {
        self.start(label);
        let (body, _) = self.block(body, known);
        let after = self.labels.remove(&label).and_then(|label| label.after);
        (body, after)
    }

    fn branches(&mut self, blocks: Vec<Block>, known: &mut Known) -> Vec<Block> {
        let before = known.take();
        let mut done = Vec::new();
        for block in blocks {
            let (block, after) = self.block(block, before.clone());
            *known = meet(known.take(), after);
            done.push(block);
        }
        done
    }

    /// Reads the variables of all blocks inside of the first `outside` ones that have a value.
    fn read_from(&mut self, outside: usize, known: &Known, output: &mut Vec<Statement>) {
        let Some(known) = known else {
            return;
        };
        let scopes = self.scopes.iter().skip(outside).flatten();
        let kept: Vec<LocalId> = scopes
            .filter(|local| known.contains(local))
            .copied()
            .collect();
        for local in kept {
            let position = usize::try_from(local.0).ok();
            let like = position.and_then(|position| self.function.locals.get(position));
            let holds = like.map_or(Holds::Value, |local| local.holds);
            if let Some(kept) = self.number("kept", None) {
                if let Some(copy) = self.function.locals.last_mut() {
                    copy.holds = holds;
                }
                output.push(Statement::Let(kept, Value::Copy(local)));
            }
        }
    }

    /// A new local without counts.
    fn number(&mut self, name: &str, site: Option<SiteId>) -> Option<LocalId> {
        let id = u32::try_from(self.function.locals.len()).ok()?;
        self.function.locals.push(Local {
            name: name.to_owned(),
            class: Class::Number,
            site,
            holds: Holds::Value,
        });
        Some(LocalId(id))
    }
}

/// What has a value after both of two ways.
fn meet(one: Known, other: Known) -> Known {
    match (one, other) {
        (None, known) | (known, None) => known,
        (Some(one), Some(other)) => Some(one.intersection(&other).copied().collect()),
    }
}
