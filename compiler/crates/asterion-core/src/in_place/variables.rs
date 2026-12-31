//! The variables whose arrays may be changed in place, and the code that keeps the mark right.

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::built_in::BuiltIn;
use crate::copies::Inside;
use crate::in_place::Holds;
use crate::in_place::elements::{self, Release};
use crate::in_place::exits::Reorder;
use crate::in_place::inlined::changers::Changers;
use crate::in_place::inlined::holds;
use crate::in_place::library::Library;
use crate::in_place::positions;
use crate::in_place::records::{self, Sharing};
use crate::in_place::refusals::found::{self, Refusal};
use crate::in_place::refusals::reasons;
use crate::in_place::tree::{self, Tree};
use crate::in_place::users::{self, Region};
use crate::pattern::Pattern;
use crate::tree::{Body, Effects, Expr, ExprId, Program, Step, Variable, VariableId};
use crate::ty::{Ty, TypeDeclaration};

impl Program {
    /// The program with changes of arrays that a target may make in place (EXP-07).
    #[must_use]
    pub fn with_arrays_changed_in_place(self) -> Self {
        self.arrays_changed_in_place().program
    }

    /// The same, and the changes in loops and clauses of handlers that copy the array, with the
    /// reason (EXP-07). Tests have none.
    #[must_use]
    pub fn arrays_changed_in_place(mut self) -> InPlace {
        let mut library = Library::new(&self);
        let types = &self.declared.types;
        reasons::copied_parameters(&self.functions, types, &mut library);
        let changers = Changers::new(&self.functions, &library);
        let mut refusals = Vec::new();
        for function in &mut self.functions {
            let (names, needs) = (&function.type_parameters, &function.needs);
            let inside = Inside::new(&self.implementations, names, needs);
            changers.put_into(&mut function.body, &library, &inside);
            refusals.extend(change_in_place(
                &mut function.body,
                &library,
                Some((function.id, types)),
            ));
        }
        for test in &mut self.tests {
            let inside = Inside::new(&self.implementations, &[], &[]);
            changers.put_into(&mut test.body, &library, &inside);
            change_in_place(&mut test.body, &library, None);
        }
        InPlace {
            program: self,
            refusals,
        }
    }
}

/// The program after the pass of [`Program::arrays_changed_in_place`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InPlace {
    /// The program with the changes in place.
    pub program: Program,
    /// The changes that copy, in the order of the functions and of the code in them.
    pub refusals: Vec<Refusal>,
}

/// A change of a variable that may happen in place.
#[derive(Clone, Copy)]
pub(super) struct Change {
    /// Reads the old array from the variable, and stays as it is.
    pub(super) receiver: ExprId,
    /// The call that makes the new array.
    pub(super) call: ExprId,
    /// What it becomes.
    pub(super) owned: BuiltIn,
    /// For an array in a record in an array, the variable with the outer array, which becomes the
    /// first argument.
    pub(super) outer: Option<VariableId>,
}

/// What [`change_in_place`] does.
#[derive(Default)]
pub(super) struct Plan {
    /// Reads that give the array to someone else.
    pub(super) shared: Vec<ExprId>,
    /// Calls that change an array.
    pub(super) changes: Vec<Change>,
    /// Reads that give away arrays in records.
    pub(super) sharings: Vec<Sharing>,
    /// Reads that give away arrays in records in arrays.
    releases: Vec<Release>,
    /// New records whose fields are made in another order.
    reorders: Vec<Reorder>,
    /// Variables that stand for a place in a step that changes an array.
    places: Vec<VariableId>,
}

/// Changes a body, and says of a function, with the types of the program, which of its changes copy.
fn change_in_place(
    body: &mut Body,
    library: &Library,
    function: Option<(ItemId, &[TypeDeclaration])>,
) -> Vec<Refusal> {
    positions::name(body, library);
    let code = Code::new(body, library);
    let plan = code.plan();
    let refusals = function.map(|(function, types)| found::of(&code, &plan, types, function));
    let refusals = refusals.unwrap_or_default();
    apply(body, plan);
    holds::hold_again(body, library);
    refusals
}

fn apply(body: &mut Body, plan: Plan) {
    for read in plan.shared {
        let variable = body.expressions.alloc(body.expressions[read].clone());
        body.expressions[read] = shared(variable);
    }
    for sharing in plan.sharings {
        share(body, sharing);
    }
    for release in plan.releases {
        self::release(body, release);
    }
    for reorder in plan.reorders {
        if let Expr::Create { fields, .. } = &mut body.expressions[reorder.create] {
            let old = fields.clone();
            let moved = reorder.order.iter().filter_map(|at| old.get(*at).cloned());
            *fields = moved.collect();
        }
    }
    for place in plan.places {
        body.variables[place].holds = Holds::Place;
    }
    for change in plan.changes {
        let (Expr::Call { arguments, .. } | Expr::BuiltIn { arguments, .. }) =
            &body.expressions[change.call]
        else {
            continue;
        };
        let mut arguments = arguments.to_vec();
        if let Some(outer) = change.outer {
            arguments.insert(0, body.expressions.alloc(Expr::Variable(outer)));
        }
        body.expressions[change.call] = Expr::BuiltIn {
            function: change.owned,
            arguments: arguments.into(),
            effects: Effects::none(),
        };
    }
}

/// Gives a read of an element the value it had, after it gives the arrays in its fields to
/// [`BuiltIn::ArrayRelease`], or gives a read of a field to it.
fn release(body: &mut Body, release: Release) {
    let read = body
        .expressions
        .alloc(body.expressions[release.read].clone());
    if release.fields.is_empty() {
        body.expressions[release.read] = Expr::BuiltIn {
            function: BuiltIn::ArrayRelease,
            arguments: [read].into(),
            effects: Effects::none(),
        };
        return;
    }
    let element = body.variables.alloc(Variable {
        name: "element".to_owned(),
        ty: release.ty,
        is_mutable: false,
        holds: Holds::Value,
    });
    let mut steps = vec![Step {
        pattern: body.patterns.alloc(Pattern::Variable(element, None)),
        value: read,
    }];
    for name in release.fields {
        let value = body.expressions.alloc(Expr::Variable(element));
        let field = body.expressions.alloc(Expr::Field { value, name });
        let released = Expr::BuiltIn {
            function: BuiltIn::ArrayRelease,
            arguments: [field].into(),
            effects: Effects::none(),
        };
        steps.push(Step {
            pattern: body.patterns.alloc(Pattern::Any),
            value: body.expressions.alloc(released),
        });
    }
    let value = body.expressions.alloc(Expr::Variable(element));
    body.expressions[release.read] = Expr::Block {
        steps: steps.into(),
        value,
    };
}

/// Gives a read of a record the value it had, after it gives the arrays inside to
/// [`BuiltIn::ArrayShare`], or gives a read of an array to it.
fn share(body: &mut Body, sharing: Sharing) {
    let read = body
        .expressions
        .alloc(body.expressions[sharing.read].clone());
    if sharing.inside.iter().all(Vec::is_empty) {
        body.expressions[sharing.read] = shared(read);
        return;
    }
    let mut steps = Vec::new();
    for inside in sharing.inside {
        let mut array = body.expressions.alloc(Expr::Variable(sharing.variable));
        for name in sharing.fields.iter().chain(&inside) {
            let field = Expr::Field {
                value: array,
                name: name.clone(),
            };
            array = body.expressions.alloc(field);
        }
        steps.push(Step {
            pattern: body.patterns.alloc(Pattern::Any),
            value: body.expressions.alloc(shared(array)),
        });
    }
    body.expressions[sharing.read] = Expr::Block {
        steps: steps.into(),
        value: read,
    };
}

/// Gives an array to [`BuiltIn::ArrayShare`].
fn shared(array: ExprId) -> Expr {
    Expr::BuiltIn {
        function: BuiltIn::ArrayShare,
        arguments: [array].into(),
        effects: Effects::none(),
    }
}

/// What is known about a body.
pub(super) struct Code<'body> {
    pub(super) body: &'body Body,
    pub(super) library: &'body Library,
    pub(super) tree: Tree,
    /// Where each variable is read.
    pub(super) reads: UnorderedMap<VariableId, Vec<ExprId>>,
    /// Where each variable is changed.
    pub(super) changes: UnorderedMap<VariableId, Vec<ExprId>>,
    /// The block that declares each variable in one of its steps.
    blocks: UnorderedMap<VariableId, ExprId>,
    /// The value of each variable that a step gives one and that never changes.
    pub(super) values: UnorderedMap<VariableId, ExprId>,
}

impl<'body> Code<'body> {
    pub(super) fn new(body: &'body Body, library: &'body Library) -> Self {
        let mut code = Self {
            body,
            library,
            tree: Tree::of(body),
            reads: UnorderedMap::default(),
            changes: UnorderedMap::default(),
            blocks: UnorderedMap::default(),
            values: UnorderedMap::default(),
        };
        // Whoever calls the function can still have the array of a parameter, which has no mark then.
        for parameter in &body.parameters {
            code.blocks.insert(*parameter, body.value);
        }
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
                for (variable, value) in kept(body, steps) {
                    code.values.insert(variable, value);
                }
            }
        }
        code
    }

    fn plan(&self) -> Plan {
        let mut plan = Plan::default();
        for (variable, _) in self.body.variables.iter() {
            let Some(region) = self.region(variable) else {
                continue;
            };
            let changes = self.changes.get(&variable).into_iter().flatten();
            let changes = changes.filter_map(|assign| self.change(&region, *assign));
            let changes: Vec<Change> = changes.collect();
            if changes.is_empty() {
                // An array, or a map in a field of the record.
                let planned = records::plan(self, &region);
                plan.changes.extend(planned.changes);
                plan.sharings.extend(planned.sharings);
                plan.reorders.extend(planned.reorders);
                plan.places.extend(planned.places);
                continue;
            }
            let mut receivers = UnorderedSet::default();
            for change in &changes {
                receivers.insert(change.receiver);
            }
            // A text has no mark, and needs none: targets with one never change a text.
            let is_text = self.body.variables[variable].ty == Ty::String;
            let reads = self.reads.get(&variable).into_iter().flatten();
            let marked = reads.filter(|_| !is_text);
            for read in marked {
                if !receivers.contains(read) && !self.keeps_nothing(&region, *read) {
                    plan.shared.push(*read);
                }
            }
            let planned = elements::plan(self, &region, &changes);
            plan.shared.extend(planned.shared);
            plan.releases.extend(planned.releases);
            plan.reorders.extend(planned.reorders);
            plan.places.extend(planned.places);
            let copies = changes.iter().filter_map(|change| self.copies_in(change));
            plan.places.extend(copies);
            plan.changes.extend(changes);
            plan.changes.extend(planned.changes);
        }
        plan
    }

    /// A `mut` variable whose reads and changes are all known, and the code that changes it.
    pub(super) fn region(&self, variable: VariableId) -> Option<Region<'_>> {
        if !self.body.variables[variable].is_mutable {
            return None;
        }
        let block = *self.blocks.get(&variable)?;
        let reached = |used: &ExprId| users::reached(&self.tree, self.body, *used, block);
        let reads = self.reads.get(&variable).into_iter().flatten();
        if !reads.map(reached).all(|found| found.is_some()) {
            return None;
        }
        let mut changers = users::Changers::Block;
        for assign in self.changes.get(&variable).into_iter().flatten() {
            changers = changers.max(reached(assign)?);
        }
        Some(Region {
            body: self.body,
            library: self.library,
            values: &self.values,
            variable,
            changers,
        })
    }

    /// `items = items.push(x)`, `items = items.set(i, x)`, or `items[i] = x`, where nothing between
    /// the read of the old array and the change can change the variable.
    fn change(&self, region: &Region<'_>, assign: ExprId) -> Option<Change> {
        let Expr::Assign { value: call, .. } = self.body.expressions[assign] else {
            return None;
        };
        let changing = self.library.changing(self.body, call)?;
        let (owned, receiver) = (changing.owned, changing.array);
        let Expr::Variable(read) = self.body.expressions[receiver] else {
            return None;
        };
        if read == region.variable {
            let is_alone = !region.may_change(call, None);
            return is_alone.then_some(Change {
                receiver,
                call,
                owned,
                outer: None,
            });
        }
        // A copy of the variable from before the positions and the new value, as in `rows[f()] = g()`.
        let block = self.tree.parent(assign)?;
        let Expr::Block { steps, .. } = &self.body.expressions[block] else {
            return None;
        };
        let copy = steps.iter().find(|step| {
            tree::kept(self.body, **step) == Some(read)
                && self.body.expressions[step.value] == Expr::Variable(region.variable)
        })?;
        let mut copies = self.reads.get(&read).into_iter().flatten();
        let is_alone = copies.all(|copied| {
            self.runs_before(*copied, block, assign)
                && (*copied == receiver || self.keeps_nothing(region, *copied))
        }) && !region.may_change(block, Some(assign));
        is_alone.then_some(Change {
            receiver: copy.value,
            call,
            owned,
            outer: None,
        })
    }

    /// Whether an expression runs where it is written in a block, before the end of the step
    /// `last`, and not later, as the code of a closure does. After that step, a copy of the
    /// variable has to have the old array.
    pub(super) fn runs_before(&self, expr: ExprId, block: ExprId, last: ExprId) -> bool {
        let Expr::Block { steps, value } = &self.body.expressions[block] else {
            return false;
        };
        let step_of = |code: ExprId| {
            let mut parts = steps.iter().map(|step| step.value).chain([*value]);
            parts.position(|part| self.is_inside(code, part))
        };
        let (Some(at), Some(last)) = (step_of(expr), step_of(last)) else {
            return false;
        };
        at <= last && self.runs_here(expr, block)
    }

    /// Whether an expression runs where it is written in the code around it.
    pub(super) fn runs_here(&self, expr: ExprId, around: ExprId) -> bool {
        users::reached(&self.tree, self.body, expr, around) == Some(users::Changers::Block)
    }

    /// The block that declares a variable in one of its steps.
    pub(super) fn declared_in(&self, variable: VariableId) -> Option<ExprId> {
        self.blocks.get(&variable).copied()
    }

    /// Where a variable is read.
    pub(super) fn reads_of(&self, variable: VariableId) -> &[ExprId] {
        self.reads.get(&variable).map_or(&[], Vec::as_slice)
    }

    /// The copy of the variable that a change reads the old array from, as `old` in
    /// `let old = rows` before `rows = array_with(old, i, x)`.
    pub(super) fn copies_in(&self, change: &Change) -> Option<VariableId> {
        let block = self.tree.parent(self.tree.parent(change.call)?)?;
        let Expr::Block { steps, .. } = &self.body.expressions[block] else {
            return None;
        };
        let copy = steps.iter().find(|step| step.value == change.receiver)?;
        tree::kept(self.body, *copy)
    }

    /// Whether an expression is `outer` or inside of it.
    pub(super) fn is_inside(&self, mut expr: ExprId, outer: ExprId) -> bool {
        while expr != outer {
            match self.tree.parent(expr) {
                Some(parent) => expr = parent,
                None => return false,
            }
        }
        true
    }

    /// Whether a read of an array only gives it to a call that reads elements or the length, and
    /// nothing changes the variable while the call has the array.
    pub(super) fn keeps_nothing(&self, region: &Region<'_>, read: ExprId) -> bool {
        let parent = self
            .tree
            .parent(read)
            .filter(|_| !self.tree.is_repeated(read));
        parent.is_some_and(|parent| {
            self.library.only_reads(self.body, parent, read) && !region.may_change(parent, None)
        })
    }
}

/// The variables that steps declare and that never change, with their values.
fn kept(body: &Body, steps: &[Step]) -> impl Iterator<Item = (VariableId, ExprId)> {
    let variable = |step: &Step| Some((tree::kept(body, *step)?, step.value));
    steps.iter().filter_map(variable)
}
