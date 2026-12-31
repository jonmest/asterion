//! The order in which functions are looked at: what a function calls comes before it. Where functions call each
//! other in a circle, the one that is found first comes last. Functions that do not need each other can be looked
//! at together.

use std::collections::BTreeSet;
use std::mem;

use asterion_mir::blocks;
use asterion_mir::{
    Block, Function, FunctionId, Local, LocalId, Program, Statement, Static, StaticField, StaticId,
    Value,
};

/// The functions of a program in groups, each after those that it calls.
pub(crate) struct Order {
    pub(crate) groups: Vec<Group>,
    /// The position of the group of each function.
    pub(crate) group_of: Vec<Option<usize>>,
    /// The positions of the groups that each group calls.
    pub(crate) needs: Vec<Vec<usize>>,
}

/// Functions that call each other in a circle, in the order in which they get simpler, or only one that does not.
pub(crate) type Group = Vec<FunctionId>;

impl Order {
    pub(crate) fn of(program: &Program) -> Self {
        let calls: Vec<Vec<FunctionId>> = (program.functions.iter())
            .map(|function| {
                let mut called = Vec::new();
                functions_in(program, &function.body, &mut called);
                called
            })
            .collect();
        let groups = groups(&calls, &callees_first(&calls));
        let mut group_of = vec![None; calls.len()];
        for (group, functions) in groups.iter().enumerate() {
            for id in functions {
                if let Some(of) = position(*id).and_then(|id| group_of.get_mut(id)) {
                    *of = Some(group);
                }
            }
        }
        let needs = groups.iter().enumerate().map(|(group, functions)| {
            let called = functions.iter().filter_map(|id| calls.get(position(*id)?));
            let needs = called.flatten();
            let needs = needs.filter_map(|id| group_of.get(position(*id)?).copied()?);
            let needs: BTreeSet<usize> = needs.filter(|need| *need != group).collect();
            needs.into_iter().collect()
        });
        Self {
            needs: needs.collect(),
            groups,
            group_of,
        }
    }
}

/// The functions that call each other in a circle, together, and each other one alone. The functions of a group have
/// their order, and what a group calls comes before it (the algorithm of Kosaraju).
fn groups(calls: &[Vec<FunctionId>], order: &[FunctionId]) -> Vec<Group> {
    let mut callers = vec![Vec::new(); calls.len()];
    for (caller, called) in (0..).map(FunctionId).zip(calls) {
        for id in called {
            if let Some(callers) = position(*id).and_then(|id| callers.get_mut(id)) {
                callers.push(caller);
            }
        }
    }
    let mut group_of = vec![None; calls.len()];
    let mut count = 0;
    for start in order.iter().rev() {
        let mut left = vec![*start];
        let mut is_new = false;
        while let Some(id) = left.pop() {
            let group = position(id).and_then(|id| group_of.get_mut(id));
            if let Some(group @ None) = group {
                *group = Some(count);
                is_new = true;
                left.extend(
                    position(id)
                        .and_then(|id| callers.get(id))
                        .into_iter()
                        .flatten(),
                );
            }
        }
        count += usize::from(is_new);
    }
    let mut groups = vec![Group::new(); count];
    for id in order {
        let group = position(*id).and_then(|id| group_of.get(id).copied()?);
        if let Some(group) = group.and_then(|group| groups.get_mut(group)) {
            group.push(*id);
        }
    }
    groups.reverse();
    groups
}

/// All functions, each after those that it calls. `calls` has them for each function.
fn callees_first(calls: &[Vec<FunctionId>]) -> Vec<FunctionId> {
    let mut order = Vec::new();
    let mut seen = vec![false; calls.len()];
    for start in (0..).map(FunctionId).take(calls.len()) {
        // Each function on the way, with what it calls and was not looked at yet.
        let mut way = Vec::new();
        enter(calls, start, &mut seen, &mut way);
        while let Some((function, called)) = way.last_mut() {
            if let Some(next) = called.pop() {
                enter(calls, next, &mut seen, &mut way);
            } else {
                order.push(*function);
                way.pop();
            }
        }
    }
    order
}

fn enter(
    calls: &[Vec<FunctionId>],
    id: FunctionId,
    seen: &mut [bool],
    way: &mut Vec<(FunctionId, Vec<FunctionId>)>,
) {
    let is_new = position(id)
        .and_then(|position| seen.get_mut(position))
        .is_some_and(|seen| !mem::replace(seen, true));
    if is_new && let Some(called) = position(id).and_then(|position| calls.get(position)) {
        way.push((id, called.clone()));
    }
}

pub(crate) fn position(FunctionId(id): FunctionId) -> Option<usize> {
    usize::try_from(id).ok()
}

pub(crate) fn local_of(function: &Function, LocalId(local): LocalId) -> Option<&Local> {
    function.locals.get(usize::try_from(local).ok()?)
}

/// The functions that a block calls or makes closures of, and those of the static closures that it names.
fn functions_in(program: &Program, Block(statements): &Block, found: &mut Vec<FunctionId>) {
    for statement in statements {
        if let Statement::Let(_, Value::Call(id, _, _) | Value::Closure(id, _)) = statement {
            found.push(*id);
        } else if let Statement::Let(_, Value::Static(id)) = statement {
            functions_of(program, *id, found);
        }
        for inner in blocks::inner_blocks(statement) {
            functions_in(program, inner, found);
        }
    }
}

fn functions_of(program: &Program, StaticId(id): StaticId, found: &mut Vec<FunctionId>) {
    let object = usize::try_from(id).ok();
    let object = object.and_then(|id| program.statics.get(id));
    let Some(Static::Object { fields, .. }) = object else {
        return;
    };
    for field in fields {
        match field {
            StaticField::Code(function) => found.push(*function),
            // An object that stands for a trait holds its functions, and one of handlers their clauses.
            StaticField::Static(id) => functions_of(program, *id, found),
            StaticField::Number(_) => {}
        }
    }
}
