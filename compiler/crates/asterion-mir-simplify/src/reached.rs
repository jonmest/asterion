//! Takes out what the program does not reach any more: functions whose code is in the place of each of their calls,
//! static objects that nobody reads, and locals that are gone.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::Unfit;
use asterion_mir::blocks;
use asterion_mir::change;
use asterion_mir::{
    Block, Class, Function, FunctionId, LocalId, Program, Statement, Static, StaticField, StaticId,
    Value,
};

/// Gives the functions and static objects that are left new numbers without gaps.
pub(crate) fn only_reached(program: &mut Program) {
    let reached = Reached::of(program);
    let functions = numbers(&reached.functions, FunctionId);
    let statics = numbers(&reached.statics, StaticId);
    keep(&mut program.functions, |id| {
        reached.functions.contains(&FunctionId(id))
    });
    keep(&mut program.statics, |id| {
        reached.statics.contains(&StaticId(id))
    });
    let rename = Rename { functions, statics };
    for function in &mut program.functions {
        rename.block(&mut function.body);
    }
    for object in &mut program.statics {
        let fields = match object {
            Static::Object { fields, .. } => fields,
            Static::Array { elements, .. } => elements,
            Static::Text(_) => continue,
        };
        for field in fields {
            match field {
                StaticField::Static(id) => rename.object(id),
                StaticField::Code(id) => rename.function(id),
                StaticField::Number(_) => {}
            }
        }
    }
    for id in program.start.iter_mut().chain(&mut program.main) {
        rename.function(id);
    }
    for test in &mut program.tests {
        rename.function(&mut test.function);
        rename.object(&mut test.module);
        rename.object(&mut test.name);
    }
}

fn numbers<Id: Copy + Ord>(reached: &BTreeSet<Id>, id: fn(u32) -> Id) -> BTreeMap<Id, Id> {
    reached.iter().copied().zip((0..).map(id)).collect()
}

fn keep<T>(all: &mut Vec<T>, is_kept: impl Fn(u32) -> bool) {
    let mut next = 0;
    all.retain(|_| {
        let id = next;
        next += 1;
        is_kept(id)
    });
}

/// What the start of the program, `main`, and the tests lead to.
#[derive(Default)]
struct Reached {
    functions: BTreeSet<FunctionId>,
    statics: BTreeSet<StaticId>,
    /// The functions whose code was not looked at yet.
    left: Vec<FunctionId>,
}

impl Reached {
    fn of(program: &Program) -> Self {
        let mut reached = Self::default();
        for id in program.start.iter().chain(&program.main) {
            reached.function(*id);
        }
        for test in &program.tests {
            reached.function(test.function);
            reached.object(program, test.module);
            reached.object(program, test.name);
        }
        while let Some(FunctionId(id)) = reached.left.pop() {
            let function = usize::try_from(id).ok();
            if let Some(function) = function.and_then(|id| program.functions.get(id)) {
                reached.block(program, &function.body);
            }
        }
        reached
    }

    fn function(&mut self, id: FunctionId) {
        if self.functions.insert(id) {
            self.left.push(id);
        }
    }

    fn object(&mut self, program: &Program, id: StaticId) {
        let mut left = vec![id];
        while let Some(id) = left.pop() {
            if !self.statics.insert(id) {
                continue;
            }
            let found = usize::try_from(id.0).ok();
            let found = found.and_then(|id| program.statics.get(id));
            let fields = match found {
                Some(Static::Object { fields, .. }) => fields,
                Some(Static::Array { elements, .. }) => elements,
                Some(Static::Text(_)) | None => continue,
            };
            for field in fields {
                match field {
                    StaticField::Static(id) => left.push(*id),
                    StaticField::Code(id) => self.function(*id),
                    StaticField::Number(_) => {}
                }
            }
        }
    }

    fn block(&mut self, program: &Program, Block(statements): &Block) {
        for statement in statements {
            if let Statement::Let(_, value) = statement {
                if let Value::Call(id, _, _) | Value::Closure(id, _) = value {
                    self.function(*id);
                } else if let Value::Static(id)
                | Value::Arithmetic {
                    unfit: Unfit::Panics(Some(id)),
                    ..
                }
                | Value::Negate {
                    unfit: Unfit::Panics(Some(id)),
                    ..
                } = value
                {
                    self.object(program, *id);
                }
            }
            for inner in blocks::inner_blocks(statement) {
                self.block(program, inner);
            }
        }
    }
}

struct Rename {
    functions: BTreeMap<FunctionId, FunctionId>,
    statics: BTreeMap<StaticId, StaticId>,
}

impl Rename {
    fn function(&self, id: &mut FunctionId) {
        *id = self.functions.get(id).copied().unwrap_or(*id);
    }

    fn object(&self, id: &mut StaticId) {
        *id = self.statics.get(id).copied().unwrap_or(*id);
    }

    fn block(&self, Block(statements): &mut Block) {
        for statement in statements {
            if let Statement::Let(_, value) = statement {
                if let Value::Call(id, _, _) | Value::Closure(id, _) = value {
                    self.function(id);
                } else if let Value::Static(id)
                | Value::Arithmetic {
                    unfit: Unfit::Panics(Some(id)),
                    ..
                }
                | Value::Negate {
                    unfit: Unfit::Panics(Some(id)),
                    ..
                } = value
                {
                    self.object(id);
                }
            }
            for inner in change::inner_blocks(statement) {
                self.block(inner);
            }
        }
    }
}

/// Gives the locals of a function that its code still names new numbers without gaps.
pub(crate) fn only_used_locals(function: &mut Function) {
    let mut used: BTreeSet<LocalId> = function.parameters.iter().copied().collect();
    named_in(&function.body, &mut used);
    // The bits of a type parameter are read with each count of a value of that type.
    let locals = (0..).map(LocalId).zip(&function.locals);
    let types = locals.filter_map(|(id, local)| match local.class {
        Class::Unknown { types, .. } if used.contains(&id) => Some(types),
        Class::Unknown { .. } | Class::Number | Class::Object => None,
    });
    let types: Vec<LocalId> = types.collect();
    used.extend(types);
    let names = numbers(&used, LocalId);
    keep(&mut function.locals, |id| used.contains(&LocalId(id)));
    let rename = |local: &mut LocalId| *local = names.get(local).copied().unwrap_or(*local);
    for local in &mut function.locals {
        if let Class::Unknown { types, .. } = &mut local.class {
            rename(types);
        }
    }
    for parameter in &mut function.parameters {
        rename(parameter);
    }
    rename_in(&mut function.body, &rename);
}

fn named_in(Block(statements): &Block, used: &mut BTreeSet<LocalId>) {
    for statement in statements {
        used.extend(blocks::locals_of(statement));
        if let Statement::Let(_, Value::Token(Class::Unknown { types, .. })) = statement {
            used.insert(*types);
        }
        for inner in blocks::inner_blocks(statement) {
            named_in(inner, used);
        }
    }
}

fn rename_in(Block(statements): &mut Block, rename: &impl Fn(&mut LocalId)) {
    for statement in statements {
        for local in change::locals_used(statement) {
            rename(local);
        }
        for local in change::locals_given(statement) {
            rename(local);
        }
        for inner in change::inner_blocks(statement) {
            rename_in(inner, rename);
        }
    }
}
