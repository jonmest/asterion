//! Finds the parameters that a function takes over, so that its caller can give its own reference away.
//!
//! ```text
//! fn added(bag: Bag, item: i64) -> Bag { { ..bag, items: bag.items.push(item) } }
//! bag = bag.added(1)
//! ```
//!
//! If `added` only borrowed `bag`, its caller would keep a reference to the old record while the function runs. So
//! the array would have two owners, and each call would copy it. A function takes a parameter over if it
//! - hands it on: into an object, a closure, or as its result, or
//! - puts something that it reads from it into a new object, as in `{ ..found, leaves: found.leaves + 1 }`: whoever
//!   gets the new record is then the only one that has the array inside, or
//! - gives it, or something that it reads from it, to something that can change it in place: a function of the
//!   runtime library, or another function that takes it over for this reason.
//!
//! A caller that still needs the value makes another reference, as the function would have done. All other
//! parameters stay borrowed, because reading costs nothing then. Lean and Koka find it in the same way.
//!
//! Only a call that names the function can know what it takes. A function whose address is a value, as that of a
//! closure, borrows everything.

use std::collections::BTreeSet;

use asterion_mir::blocks;
use asterion_mir::change;
use asterion_mir::ownership;
use asterion_mir::{
    Block, Convention, Function, FunctionId, LocalId, Program, Statement, Static, StaticField,
    Taken, Value,
};

use crate::about;

/// Why a value is taken over. The larger one counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Interest {
    /// It is only read.
    #[default]
    Nothing,
    /// It is handed on.
    Keeps,
    /// It goes into a new object.
    Rebuilds,
    /// It, or something inside of it, changes in place if nobody else has it.
    Changes,
}

/// What some code does with a value.
#[derive(Debug, Clone, Copy)]
enum Use {
    /// This.
    Is(Interest),
    /// What the function does with the parameter at the position.
    Argument(FunctionId, usize),
    /// What happens to the other local, which has the same value.
    Same(LocalId),
    /// What happens to the other local, which is a part of it.
    Part(LocalId),
}

/// The uses of the locals of a function.
struct Uses {
    parameters: Vec<LocalId>,
    /// By the number of the local.
    of: Vec<Vec<Use>>,
}

/// What each function does with its parameters, by the positions of both.
struct Found(Vec<Vec<Interest>>);

impl Found {
    fn of(&self, FunctionId(function): FunctionId, position: usize) -> Interest {
        let function = usize::try_from(function).ok();
        let found = function.and_then(|function| self.0.get(function)?.get(position));
        found.copied().unwrap_or_default()
    }
}

/// Finds what each function of a program takes over, and tells the functions and their calls.
pub(crate) fn find(program: &mut Program) {
    let addressed = addressed(program);
    let functions = (0..).map(FunctionId).zip(&program.functions);
    let uses = functions.map(|(id, function)| {
        let can_take = function.convention == Convention::Code && !addressed.contains(&id);
        can_take.then(|| Uses::of(function))
    });
    let uses: Vec<Option<Uses>> = uses.collect();
    let nothing = |uses: &Option<Uses>| {
        let count = uses.as_ref().map_or(0, |uses| uses.parameters.len());
        vec![Interest::Nothing; count]
    };
    let mut found = Found(uses.iter().map(nothing).collect());
    let mut has_grown = true;
    while has_grown {
        has_grown = false;
        for (position, uses) in uses.iter().enumerate().rev() {
            let Some(uses) = uses else { continue };
            let interests = uses.interests(&found);
            if let Some(known) = found.0.get_mut(position)
                && *known != interests
            {
                *known = interests;
                has_grown = true;
            }
        }
    }
    for (function, interests) in program.functions.iter_mut().zip(&found.0) {
        function.taken = taken(interests);
    }
    for function in &mut program.functions {
        tell_calls(&mut function.body, &found);
    }
}

fn taken(interests: &[Interest]) -> Taken {
    let interests = interests.iter().enumerate();
    let all = interests.filter(|(_, interest)| **interest != Interest::Nothing);
    all.fold(Taken::NOTHING, |taken, (position, _)| taken.and(position))
}

fn tell_calls(Block(statements): &mut Block, found: &Found) {
    for statement in statements {
        if let Statement::Let(_, Value::Call(FunctionId(function), _, takes)) = statement {
            let function = usize::try_from(*function).ok();
            let interests = function.and_then(|function| found.0.get(function));
            *takes = interests.map_or(Taken::NOTHING, |interests| taken(interests));
        }
        for inner in change::inner_blocks(statement) {
            tell_calls(inner, found);
        }
    }
}

/// The functions whose address is a value.
fn addressed(program: &Program) -> BTreeSet<FunctionId> {
    let mut found = BTreeSet::new();
    for known in &program.statics {
        if let Static::Object { fields, .. } = known {
            found.extend(fields.iter().filter_map(|field| match field {
                StaticField::Code(function) => Some(*function),
                StaticField::Number(_) | StaticField::Static(_) => None,
            }));
        }
    }
    for function in &program.functions {
        closures_in(&function.body, &mut found);
    }
    found
}

fn closures_in(Block(statements): &Block, found: &mut BTreeSet<FunctionId>) {
    for statement in statements {
        if let Statement::Let(_, Value::Closure(function, _)) = statement {
            found.insert(*function);
        }
        for inner in blocks::inner_blocks(statement) {
            closures_in(inner, found);
        }
    }
}

impl Uses {
    fn of(function: &Function) -> Self {
        let mut uses = Self {
            parameters: function.parameters.clone(),
            of: vec![Vec::new(); function.locals.len()],
        };
        uses.scan(&function.body);
        // A number has no reference.
        for (uses, local) in uses.of.iter_mut().zip(&function.locals) {
            if !local.class.is_counted() {
                uses.clear();
            }
        }
        uses
    }

    fn add(&mut self, LocalId(local): LocalId, used: Use) {
        let position = usize::try_from(local).ok();
        if let Some(uses) = position.and_then(|position| self.of.get_mut(position)) {
            uses.push(used);
        }
    }

    fn scan(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.note(statement);
            for inner in blocks::inner_blocks(statement) {
                self.scan(inner);
            }
        }
    }

    fn note(&mut self, statement: &Statement) {
        match statement {
            Statement::Let(local, Value::Copy(from)) | Statement::Set(local, from) => {
                self.add(*from, Use::Same(*local));
            }
            Statement::Let(local, Value::Field(from, _) | Value::Element(from, _)) => {
                self.add(*from, Use::Part(*local));
            }
            Statement::Let(_, Value::Call(function, arguments, _)) => {
                for (position, argument) in arguments.iter().enumerate() {
                    self.add(*argument, Use::Argument(*function, position));
                }
            }
            Statement::Let(_, value) => {
                let interest = if ownership::changes_argument(value).is_some() {
                    Interest::Changes
                } else if matches!(value, Value::New { .. }) {
                    Interest::Rebuilds
                } else {
                    Interest::Keeps
                };
                for local in ownership::taken_over(value) {
                    self.add(local, Use::Is(interest));
                }
            }
            Statement::TrySet { array, .. } | Statement::TryPush { array, .. } => {
                self.add(*array, Use::Is(Interest::Changes));
                let taken = about::taken_by(statement)
                    .into_iter()
                    .filter(|local| local != array);
                for local in taken {
                    self.add(local, Use::Is(Interest::Keeps));
                }
            }
            Statement::Declare(_)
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
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => {
                for local in about::taken_by(statement) {
                    self.add(local, Use::Is(Interest::Keeps));
                }
            }
        }
    }

    /// What the function does with each of its parameters, if others do what is found so far.
    fn interests(&self, found: &Found) -> Vec<Interest> {
        let parameters = self.parameters.iter();
        parameters
            .map(|parameter| self.interest(*parameter, found))
            .collect()
    }

    fn interest(&self, parameter: LocalId, found: &Found) -> Interest {
        let mut largest = Interest::Nothing;
        let mut seen = BTreeSet::new();
        let mut left = vec![(parameter, Reached::Itself)];
        while let Some((local, reached)) = left.pop() {
            if !seen.insert((local, reached)) {
                continue;
            }
            let position = usize::try_from(local.0).ok();
            let uses = position.and_then(|position| self.of.get(position));
            for used in uses.into_iter().flatten() {
                let interest = match used {
                    Use::Is(interest) => *interest,
                    Use::Argument(function, position) => found.of(*function, *position),
                    Use::Same(other) => {
                        left.push((*other, reached));
                        continue;
                    }
                    Use::Part(other) => {
                        left.push((*other, Reached::Part));
                        continue;
                    }
                };
                // To hand on a part alone, as `person.name` does, nobody needs the whole.
                if reached == Reached::Itself || interest >= Interest::Rebuilds {
                    largest = largest.max(interest);
                }
            }
        }
        largest
    }
}

/// How a local has something of a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reached {
    Itself,
    Part,
}
