//! The variables whose arrays may be changed in place, and the code that keeps the mark right.

use asterion_span::UnorderedMap;

use crate::built_in::BuiltIn;
use crate::in_place::library::Library;
use crate::in_place::tree::{self, Link, Reach, Tree};
use crate::pattern::Pattern;
use crate::tree::{Body, Effects, Expr, ExprId, Program, VariableId};
use crate::ty::Ty;

impl Program {
    /// The program with changes of arrays that a target may make in place (EXP-07).
    #[must_use]
    pub fn with_arrays_changed_in_place(mut self) -> Self {
        let library = Library::new(&self);
        for function in &mut self.functions {
            change_in_place(&mut function.body, &library);
        }
        for test in &mut self.tests {
            change_in_place(&mut test.body, &library);
        }
        self
    }
}

/// A change of a variable that may happen in place.
struct Change {
    /// Reads the old array from the variable, and stays as it is.
    receiver: ExprId,
    /// The call that makes the new array.
    call: ExprId,
    /// What it becomes.
    owned: BuiltIn,
}

/// What [`change_in_place`] does.
#[derive(Default)]
struct Plan {
    /// Reads that give the array to someone else.
    shared: Vec<ExprId>,
    /// Calls that change an array.
    changes: Vec<Change>,
}

fn change_in_place(body: &mut Body, library: &Library) {
    let plan = Code::new(body, library).plan();
    for read in plan.shared {
        let variable = body.expressions.alloc(body.expressions[read].clone());
        body.expressions[read] = Expr::BuiltIn {
            function: BuiltIn::ArrayShare,
            arguments: [variable].into(),
            effects: Effects::none(),
        };
    }
    for change in plan.changes {
        let (Expr::Call { arguments, .. } | Expr::BuiltIn { arguments, .. }) =
            &body.expressions[change.call]
        else {
            continue;
        };
        body.expressions[change.call] = Expr::BuiltIn {
            function: change.owned,
            arguments: arguments.clone(),
            effects: Effects::none(),
        };
    }
}

/// What is known about a body.
struct Code<'body> {
    body: &'body Body,
    library: &'body Library,
    tree: Tree,
    /// Where each variable is read.
    reads: UnorderedMap<VariableId, Vec<ExprId>>,
    /// Where each variable is changed.
    changes: UnorderedMap<VariableId, Vec<ExprId>>,
    /// The block that declares each variable in one of its steps.
    blocks: UnorderedMap<VariableId, ExprId>,
}

impl<'body> Code<'body> {
    fn new(body: &'body Body, library: &'body Library) -> Self {
        let mut code = Self {
            body,
            library,
            tree: Tree::of(body),
            reads: UnorderedMap::default(),
            changes: UnorderedMap::default(),
            blocks: UnorderedMap::default(),
        };
        for id in code.tree.all() {
            let (id, expr) = (*id, &body.expressions[*id]);
            if let Expr::Variable(variable) = expr {
                code.reads.or_default(*variable).push(id);
            }
            if let Expr::Assign { variable, .. } = expr {
                code.changes.or_default(*variable).push(id);
            }
            if let Expr::Block { steps, .. } = expr {
                for variable in tree::declared(body, steps) {
                    code.blocks.insert(variable, id);
                }
            }
        }
        code
    }

    fn plan(&self) -> Plan {
        let mut plan = Plan::default();
        for (variable, _) in self.body.variables.iter() {
            let Some(changes) = self.changes_in_place(variable) else {
                continue;
            };
            let receivers: Vec<ExprId> = changes.iter().map(|change| change.receiver).collect();
            for read in self.reads.get(&variable).into_iter().flatten() {
                if !receivers.contains(read) && !self.keeps_nothing(*read) {
                    plan.shared.push(*read);
                }
            }
            plan.changes.extend(changes);
        }
        plan
    }

    /// The changes of a variable that may happen in place, if there are any.
    fn changes_in_place(&self, variable: VariableId) -> Option<Vec<Change>> {
        let declared = &self.body.variables[variable];
        if !declared.is_mutable || !matches!(declared.ty, Ty::Array(_)) {
            return None;
        }
        let block = *self.blocks.get(&variable)?;
        let reads = self.reads.get(&variable).into_iter().flatten();
        let changes = self.changes.get(&variable).into_iter().flatten();
        let mut uses = reads.chain(changes.clone());
        if !uses.all(|used| self.runs_in(*used, block)) {
            return None;
        }
        let found = changes.filter_map(|assign| self.change(variable, *assign));
        let found: Vec<Change> = found.collect();
        (!found.is_empty()).then_some(found)
    }

    /// Whether code runs as a part of a block, and not later, as a closure does.
    fn runs_in(&self, mut expr: ExprId, block: ExprId) -> bool {
        while expr != block {
            if self.tree.is_repeated(expr) {
                return false;
            }
            match self.tree.link(expr) {
                Some(Link {
                    expr: parent,
                    reach: Reach::Here,
                }) => expr = parent,
                Some(Link {
                    reach: Reach::Later,
                    ..
                })
                | None => return false,
            }
        }
        true
    }

    /// `items = items.push(x)`, `items = items.set(i, x)`, or `items[i] = x`.
    fn change(&self, variable: VariableId, assign: ExprId) -> Option<Change> {
        let Expr::Assign { value: call, .. } = self.body.expressions[assign] else {
            return None;
        };
        let changing = self.library.changing(self.body, call)?;
        let (owned, receiver) = (changing.owned, changing.array);
        let Expr::Variable(read) = self.body.expressions[receiver] else {
            return None;
        };
        if read == variable {
            let is_alone = !self.is_changed_inside(variable, call, assign);
            return is_alone.then_some(Change {
                receiver,
                call,
                owned,
            });
        }
        // A copy of the variable from before the positions and the new value, as in `rows[f()] = g()`.
        let block = self.tree.parent(assign)?;
        let Expr::Block { steps, .. } = &self.body.expressions[block] else {
            return None;
        };
        let copy = steps.iter().find(|step| {
            self.body.patterns[step.pattern] == Pattern::Variable(read, None)
                && self.body.expressions[step.value] == Expr::Variable(variable)
        })?;
        let mut copies = self.reads.get(&read).into_iter().flatten();
        let is_alone = copies.all(|copied| *copied == receiver || self.keeps_nothing(*copied))
            && !self.is_changed_inside(variable, block, assign);
        is_alone.then_some(Change {
            receiver: copy.value,
            call,
            owned,
        })
    }

    /// Whether code changes a variable anywhere inside, other than with `assign`.
    fn is_changed_inside(&self, variable: VariableId, code: ExprId, assign: ExprId) -> bool {
        let mut changes = self.changes.get(&variable).into_iter().flatten();
        changes.any(|other| *other != assign && self.is_inside(*other, code))
    }

    fn is_inside(&self, mut expr: ExprId, code: ExprId) -> bool {
        while expr != code {
            let Some(parent) = self.tree.parent(expr) else {
                return false;
            };
            expr = parent;
        }
        true
    }

    /// Whether a read of an array only gives it to a call that reads elements or the length.
    fn keeps_nothing(&self, read: ExprId) -> bool {
        let parent = self
            .tree
            .parent(read)
            .filter(|_| !self.tree.is_repeated(read));
        parent.is_some_and(|parent| self.library.only_reads(self.body, parent, read))
    }
}
