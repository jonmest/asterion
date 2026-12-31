//! For which functions it is worth it that their result comes in words.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::{
    Block, Class, Function, FunctionId, LocalId, Program, Statement, Value, blocks,
};
use asterion_span::Cores;

use super::layout::Layout;
use crate::order;

/// How many functions a processor takes at once.
const TOGETHER: usize = 64;

/// Leaves out the functions whose result no caller opens or gives on in words, and those of which a caller needs the
/// result as one word.
///
/// `calls` says which functions call one of them. The others are not looked at.
pub(crate) fn keep(
    program: &Program,
    calls: &[bool],
    layouts: &mut [Option<Layout>],
    cores: Cores,
) {
    let functions = program.functions.iter().enumerate().zip(calls);
    let functions = functions
        .filter(|(_, calls)| **calls)
        .map(|(function, _)| function);
    let functions: Vec<(usize, &Function)> = functions.collect();
    let uses = cores.map(functions.chunks(TOGETHER).collect(), |part| {
        let part = part.iter();
        let uses = part.map(|(at, function)| Uses::of(*at, function, layouts));
        uses.collect::<Vec<Uses>>()
    });
    let uses: Vec<Uses> = uses.into_iter().flatten().collect();
    let needed = uses.iter().flat_map(|uses| &uses.needs_object);
    for called in needed {
        if let Some(layout) = order::position(*called).and_then(|at| layouts.get_mut(at)) {
            *layout = None;
        }
    }
    // Whoever gives a result on needs its words only if somebody needs those of its own.
    let mut useful = vec![false; layouts.len()];
    let mut left: Vec<FunctionId> = uses.iter().flat_map(|uses| &uses.opened).copied().collect();
    let by_function: BTreeMap<usize, &Uses> = uses.iter().map(|uses| (uses.at, uses)).collect();
    while let Some(called) = left.pop() {
        let Some(at) = order::position(called) else {
            continue;
        };
        if let (Some(useful @ false), Some(Some(_))) = (useful.get_mut(at), layouts.get(at)) {
            *useful = true;
            let given_on = by_function.get(&at).map(|uses| &uses.given_on);
            left.extend(given_on.into_iter().flatten());
        }
    }
    for (layout, useful) in layouts.iter_mut().zip(useful) {
        if !useful {
            *layout = None;
        }
    }
}

/// What a function does with the results of functions that can give words.
struct Uses {
    at: usize,
    /// The functions whose results it opens.
    opened: Vec<FunctionId>,
    /// Those whose results it gives back itself.
    given_on: Vec<FunctionId>,
    /// Those whose results it needs as one word.
    needs_object: Vec<FunctionId>,
}

impl Uses {
    fn of(at: usize, function: &Function, layouts: &[Option<Layout>]) -> Self {
        let gives_words = |called: FunctionId| {
            let layout = order::position(called).and_then(|at| layouts.get(at));
            matches!(layout, Some(Some(_)))
        };
        let mut calls: Vec<(LocalId, FunctionId)> = Vec::new();
        let mut needs_object = Vec::new();
        let mut opened = BTreeSet::new();
        let mut returned = BTreeSet::new();
        let mut copied = Vec::new();
        let mut left = vec![&function.body];
        while let Some(Block(statements)) = left.pop() {
            let mut call = None;
            for statement in statements {
                if let (Some((local, called)), Statement::Stopped { then, .. }) = (call, statement)
                    && names(then, local)
                {
                    // The local is zero there.
                    needs_object.push(called);
                }
                call = None;
                if let Statement::Let(_, Value::Tag(object) | Value::Field(object, _)) = statement {
                    opened.insert(*object);
                } else if let Statement::Set(local, from)
                | Statement::Let(local, Value::Copy(from)) = statement
                {
                    copied.push((*local, *from));
                } else if let Statement::Return(local) = statement {
                    returned.insert(*local);
                } else if let Statement::Let(local, Value::Call(called, ..)) = statement
                    && gives_words(*called)
                {
                    call = Some((*local, *called));
                    calls.push((*local, *called));
                    let class = order::local_of(function, *local).map(|local| local.class);
                    needs_object.extend((class != Some(Class::Object)).then_some(*called));
                }
                left.extend(blocks::inner_blocks(statement));
            }
        }
        also_under_other_names(&mut opened, &copied);
        also_under_other_names(&mut returned, &copied);
        let among = |locals: &BTreeSet<LocalId>| {
            let calls = calls.iter().filter(|(local, _)| locals.contains(local));
            calls.map(|(_, called)| *called).collect()
        };
        Self {
            at,
            opened: among(&opened),
            given_on: among(&returned),
            needs_object,
        }
    }
}

/// Adds the locals that give their values to these.
fn also_under_other_names(locals: &mut BTreeSet<LocalId>, copied: &[(LocalId, LocalId)]) {
    let mut left: Vec<LocalId> = locals.iter().copied().collect();
    while let Some(local) = left.pop() {
        let given = copied.iter().filter(|(to, _)| *to == local);
        for (_, from) in given {
            if locals.insert(*from) {
                left.push(*from);
            }
        }
    }
}

/// Whether a block names a local.
fn names(Block(statements): &Block, local: LocalId) -> bool {
    statements.iter().any(|statement| {
        blocks::locals_of(statement).contains(&local)
            || blocks::inner_blocks(statement)
                .into_iter()
                .any(|inner| names(inner, local))
    })
}
