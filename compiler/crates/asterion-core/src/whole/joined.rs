//! Lets the name of a changed value take the variable of the old one, if nobody needs the old value after that, so
//! that the change can happen in place (EXP-07, EXP-30).
//!
//! ```text
//! loop { let more = all.push(left); left = left - 1; all = more; continue }
//!
//! loop { all = all.push(left); left = left - 1; continue }
//! ```
//!
//! A person can write the same, and means the same. With two variables, the array has two names while the
//! next step runs, so that step would copy it, and a loop with it takes a time that grows with the square of its
//! rounds. This is the usual way to write a function that calls itself at its end: `let more = all.push(left)`, and
//! then `go(left - 1, more)`.
//!
//! On each way through the code after `let more = ..`, either `all` gets a new value before anybody reads
//! it, and `more` is not read after that, or the code leaves the function. Variables that a closure, a clause, or
//! deferred code has as well keep their names, and so does one in code whose failure is caught while the other one
//! is declared outside of that.

use std::mem;

use asterion_span::{UnorderedMap, UnorderedSet};

use crate::copies;
use crate::in_place;
use crate::pattern::Pattern;
use crate::tree::{Arm, Body, Expr, ExprId, Literal, LoopId, Program, Step, VariableId};
use crate::whole::places::Places;

/// How often it looks again at a body, for blocks that a change made new.
const DEPTH: usize = 3;

/// How many expressions it looks at in one body. A longer function keeps some of its names.
const MOST: usize = 1_000_000;

impl Program {
    /// The program in which a changed value stays in its variable, whatever name it got for a moment.
    #[must_use]
    pub fn with_names_joined(mut self) -> Self {
        let mut functions = mem::take(&mut self.functions);
        let mut tests = mem::take(&mut self.tests);
        let functions_and_tests = (functions.iter_mut().map(|function| &mut function.body))
            .chain(tests.iter_mut().map(|test| &mut test.body));
        for body in functions_and_tests {
            for _ in 0..DEPTH {
                if !join(&self, body) {
                    break;
                }
            }
        }
        self.functions = functions;
        self.tests = tests;
        self
    }
}

/// Joins what it finds. `false` if that is nothing.
fn join(program: &Program, body: &mut Body) -> bool {
    let code = copies::all_code(body);
    let mut given = UnorderedSet::default();
    for id in &code {
        if let Expr::Assign { variable, .. } = &body.expressions[*id]
            && program.can_grow(&body.variables[*variable].ty)
        {
            given.insert(*variable);
        }
    }
    if given.is_empty() {
        return false;
    }
    let mut places = Places::of(body);
    let tails = tails(body, &code);
    let mut budget = MOST;
    let mut has_changed = false;
    for id in code {
        // `{ state with count: 1 }` keeps the old record in a variable, which the change in place knows as it is.
        if in_place::new_record(body, id).is_some() {
            continue;
        }
        let around = tails.get(&id).copied();
        let mut position = 0;
        while let Expr::Block { steps, .. } = &body.expressions[id]
            && let Some(step) = steps.get(position).copied()
        {
            let making = Making {
                block: id,
                position,
            };
            let joined = pair(body, &given, &places, step).into_iter().find(|pair| {
                match after(body, *pair, making, &mut budget) {
                    // The value of the block is what the old variable gets next.
                    Some(State::New) => around == Some(pair.old),
                    Some(State::Given | State::Gone) => true,
                    Some(State::Mixed) | None => false,
                }
            });
            if let Some(pair) = joined {
                put(body, &mut places, pair, making);
                has_changed = true;
            }
            position += 1;
        }
    }
    if has_changed {
        // `all = all` would be a second name for the array.
        for id in copies::all_code(body) {
            if is_nothing(body, &body.expressions[id]) {
                body.expressions[id] = Expr::Literal(Literal::Unit);
            }
        }
        // `all = { all = all.push(x); all }` has nothing left to give at its end.
        in_place::into_branches(body, |body, variable, value| {
            given.contains(&variable) && body.expressions[value] == Expr::Variable(variable)
        });
        copies::without_unused(body);
    }
    has_changed
}

/// The variable with the old value, and the one with the new.
#[derive(Debug, Clone, Copy)]
struct Pair {
    old: VariableId,
    new: VariableId,
}

/// The step that makes the new value.
#[derive(Debug, Clone, Copy)]
struct Making {
    block: ExprId,
    /// Which step of the block it is.
    position: usize,
}

/// The variables that a step could join, if it makes a new value from old ones.
fn pair(body: &Body, given: &UnorderedSet<VariableId>, places: &Places, step: Step) -> Vec<Pair> {
    let Pattern::Variable(new, None) = body.patterns[step.pattern] else {
        return Vec::new();
    };
    let Some(place) = places.only(new) else {
        return Vec::new();
    };
    let mut found: Vec<Pair> = Vec::new();
    for id in copies::code_here(body, step.value) {
        if let Expr::Variable(old) = body.expressions[id]
            && given.contains(&old)
            && found.iter().all(|pair| pair.old != old)
            && old != new
            && body.variables[old].ty == body.variables[new].ty
            && places.only(old) == Some(place)
        {
            found.push(Pair { old, new });
        }
    }
    found
}

/// For each block whose value is what an assignment gives, the variable that gets it.
fn tails(body: &Body, code: &[ExprId]) -> UnorderedMap<ExprId, VariableId> {
    let mut tails = UnorderedMap::default();
    for id in code {
        let Expr::Assign { value, variable } = &body.expressions[*id] else {
            continue;
        };
        let mut left = vec![*value];
        while let Some(value) = left.pop() {
            if let Expr::Block { steps, value: last } = &body.expressions[value] {
                let mut steps = steps.iter().map(|step| &body.expressions[step.value]);
                if !steps.any(|step| matches!(step, Expr::Defer { .. })) {
                    tails.insert(value, *variable);
                    left.push(*last);
                }
            } else if let Expr::Match { arms, .. } = &body.expressions[value] {
                left.extend(arms.iter().map(|arm| arm.value));
            }
        }
    }
    tails
}

/// Which of the two variables has the value that the code goes on with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// The new one, and nobody has read the old one since.
    New,
    /// The old one got its next value.
    Given,
    /// It depends on the way.
    Mixed,
    /// The code is left before this.
    Gone,
}

impl State {
    /// What holds where two ways meet.
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Gone, state) | (state, Self::Gone) => state,
            (one, other) if one == other => one,
            (Self::New | Self::Given | Self::Mixed, Self::New | Self::Given | Self::Mixed) => {
                Self::Mixed
            }
        }
    }
}

/// What holds at the end of a block, after the step that makes the new value. `None` if the two need a variable
/// each.
fn after(body: &Body, pair: Pair, making: Making, budget: &mut usize) -> Option<State> {
    let Expr::Block { steps, value } = &body.expressions[making.block] else {
        return None;
    };
    let mut walk = Walk {
        body,
        pair,
        loops: Vec::new(),
        budget,
    };
    let rest = steps
        .iter()
        .skip(making.position + 1)
        .map(|step| step.value);
    walk.all(rest.chain([*value]), State::New)
}

/// A walk through code in the order in which it runs.
struct Walk<'body, 'left> {
    body: &'body Body,
    pair: Pair,
    /// The loops around the current code that began on this walk, with what held there.
    loops: Vec<(LoopId, State)>,
    /// How many expressions it may still look at.
    budget: &'left mut usize,
}

impl Walk<'_, '_> {
    fn all(&mut self, code: impl Iterator<Item = ExprId>, state: State) -> Option<State> {
        let mut state = state;
        for id in code {
            state = self.run(id, state)?;
        }
        Some(state)
    }

    fn run(&mut self, id: ExprId, state: State) -> Option<State> {
        if state == State::Gone {
            return Some(state);
        }
        *self.budget = self.budget.checked_sub(1)?;
        let Pair { old, new } = self.pair;
        let expression = &self.body.expressions[id];
        if let Expr::Variable(variable) = expression {
            let is_right = (*variable != old || state == State::Given)
                && (*variable != new || state == State::New);
            return is_right.then_some(state);
        }
        if is_nothing(self.body, expression) {
            return Some(state);
        }
        if let Expr::Assign { variable, value } = expression {
            let state = self.run(*value, state)?;
            return if state == State::Gone {
                Some(state)
            } else if *variable == old {
                Some(State::Given)
            } else if *variable == new {
                (state == State::New).then_some(state)
            } else {
                Some(state)
            };
        }
        if let Expr::Match { value, arms } = expression {
            let state = self.run(*value, state)?;
            return self.arms(arms, state);
        }
        if let Expr::Loop { id, body } = expression {
            self.loops.push((*id, state));
            let stays = self.stays(*body, state);
            self.loops.pop();
            return stays?.then_some(state);
        }
        if let Expr::Break(around) | Expr::Continue(around) = expression {
            let mut inside = self.loops.iter();
            let wanted = inside.find(|(id, _)| id == around);
            // Outside of this code, only the old variable is known.
            let wanted = wanted.map_or(State::Given, |(_, state)| *state);
            return (state == wanted).then_some(State::Gone);
        }
        if let Expr::Return(value) | Expr::Panic(value) = expression {
            self.run(*value, state)?;
            return Some(State::Gone);
        }
        if let Expr::Try { value, .. } | Expr::Handle { value, .. } = expression {
            // The code in it can be left anywhere.
            return self.stays(*value, state)?.then_some(state);
        }
        let children = in_place::children(expression).into_iter();
        let here = children.filter(|link| link.reach == in_place::Reach::Here);
        self.all(here.map(|link| link.expr), state)
    }

    fn arms(&mut self, arms: &[Arm], state: State) -> Option<State> {
        let mut end = State::Gone;
        for arm in arms {
            if let Some(condition) = arm.condition
                && !self.stays(condition, state)?
            {
                return None;
            }
            end = end.or(self.run(arm.value, state)?);
        }
        Some(end)
    }

    /// Whether what holds before some code also holds wherever that code ends.
    fn stays(&mut self, code: ExprId, state: State) -> Option<bool> {
        let end = self.run(code, state)?;
        Some(end == state || end == State::Gone)
    }
}

/// Puts the new value into the old variable, which all code then reads.
fn put(body: &mut Body, places: &mut Places, pair: Pair, making: Making) {
    let Pair { old, new } = pair;
    let Making { block, position } = making;
    for used in places.move_uses(new, old) {
        if let Expr::Variable(variable) | Expr::Assign { variable, .. } =
            &mut body.expressions[used.by]
        {
            *variable = old;
        }
    }
    let nothing = body.patterns.alloc(Pattern::Any);
    let Expr::Block { steps, .. } = &body.expressions[block] else {
        return;
    };
    let mut steps = steps.clone();
    if let Some(step) = steps.get_mut(position) {
        step.pattern = nothing;
        step.value = body.expressions.alloc(Expr::Assign {
            variable: old,
            value: step.value,
        });
    }
    if let Expr::Block { steps: all, .. } = &mut body.expressions[block] {
        *all = steps;
    }
}

/// Whether an expression is `all = all`.
fn is_nothing(body: &Body, expression: &Expr) -> bool {
    matches!(expression, Expr::Assign { variable, value }
        if body.expressions[*value] == Expr::Variable(*variable))
}
