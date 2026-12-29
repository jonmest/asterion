//! Gives each part of a tuple a variable of its own, if the tuple is in a `mut` variable and can have an array or
//! text in it, so that the next step can change that in place (EXP-07).
//!
//! ```text
//! let mut state = ([], 0)
//! loop { let (all, sum) = state; state = (all.push(x), sum + x) }
//! state
//!
//! let mut state.0 = []; let mut state.1 = 0
//! loop { let all = state.0; let sum = state.1; state.0 = all.push(x); state.1 = sum + x }
//! (state.0, state.1)
//! ```
//!
//! A person can write the same, and nobody can tell the difference: no code sees the variable while only some
//! of its parts have their new value. One part waits in a variable if the code for a later one needs the old
//! value. A tuple that a closure, a clause, or deferred code has as well stays as it is, and so does one that
//! gets a new value in code whose failure is caught in the same function.

use std::mem;

use asterion_span::UnorderedMap;

use crate::copies;
use crate::in_place::{self, Holds};
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, Literal, Program, Step, Variable, VariableId};
use crate::ty::Ty;
use crate::whole::places::Places;
use crate::whole::together;

/// How deep tuples can be in each other.
const DEPTH: usize = 3;

impl Program {
    /// The program with a variable for each part of a tuple that changes and can grow.
    #[must_use]
    pub fn with_parts(mut self) -> Self {
        let mut functions = mem::take(&mut self.functions);
        let mut tests = mem::take(&mut self.tests);
        let functions_and_tests = (functions.iter_mut().map(|function| &mut function.body))
            .chain(tests.iter_mut().map(|test| &mut test.body));
        for body in functions_and_tests {
            for _ in 0..DEPTH {
                if !split(&self, body) {
                    break;
                }
            }
        }
        self.functions = functions;
        self.tests = tests;
        self
    }
}

/// Splits the tuples of a body. `false` if it has none.
fn split(program: &Program, body: &mut Body) -> bool {
    let mut all: Vec<VariableId> = Vec::new();
    for (id, variable) in body.variables.iter() {
        if variable.is_mutable
            && matches!(variable.ty, Ty::Tuple(_))
            && program.can_grow(&variable.ty)
        {
            all.push(id);
        }
    }
    if all.is_empty() {
        return false;
    }
    in_place::into_branches(body, |body, variable, value| {
        all.contains(&variable) && matches!(body.expressions[value], Expr::Tuple(_))
    });
    let places = Places::of(body);
    all.retain(|variable| can_split(body, &places, *variable));
    let mut parts = UnorderedMap::default();
    for variable in all {
        parts.insert(variable, parts_of(body, variable));
    }
    let has_some = !parts.is_empty();
    if has_some {
        Split { body, parts }.all();
    }
    has_some
}

/// Whether a variable can become one for each part. It is not worth it without a step that writes a new tuple.
fn can_split(body: &Body, places: &Places, variable: VariableId) -> bool {
    let Some(declared) = places.only(variable) else {
        return false;
    };
    let mut has_tuple = false;
    for used in places.uses(variable) {
        if let Expr::Assign { value, .. } = body.expressions[used.by] {
            let is_tuple = matches!(body.expressions[value], Expr::Tuple(_));
            if !is_tuple || used.place.caught != declared.caught {
                return false;
            }
            has_tuple = true;
        }
    }
    has_tuple
}

/// The variables for the parts of a tuple.
fn parts_of(body: &mut Body, variable: VariableId) -> Vec<VariableId> {
    let whole = body.variables[variable].clone();
    let Ty::Tuple(types) = &whole.ty else {
        return Vec::new();
    };
    let parts = types.iter().enumerate();
    let parts = parts.map(|(position, ty)| {
        body.variables.alloc(Variable {
            name: format!("{}.{position}", whole.name),
            ty: ty.clone(),
            ..whole.clone()
        })
    });
    parts.collect()
}

/// A body on its way to variables for the parts of its tuples.
struct Split<'body> {
    body: &'body mut Body,
    parts: UnorderedMap<VariableId, Vec<VariableId>>,
}

impl Split<'_> {
    fn all(&mut self) {
        self.inputs();
        // The reads of one part and of all of them come first, because they are reads of the whole tuple.
        for id in copies::all_code(self.body) {
            self.parts_read(id);
        }
        for id in copies::all_code(self.body) {
            if let Expr::Variable(variable) = self.body.expressions[id]
                && let Some(parts) = self.parts.get(&variable)
            {
                let parts = parts.iter().map(|part| Expr::Variable(*part));
                let parts = parts.map(|part| self.body.expressions.alloc(part));
                self.body.expressions[id] = Expr::Tuple(parts.collect());
            }
        }
        for id in copies::all_code(self.body) {
            self.changes(id);
        }
        copies::without_unused(self.body);
    }

    /// Takes the parameters apart that are split.
    fn inputs(&mut self) {
        let mut steps = Vec::new();
        for position in 0..self.body.parameters.len() {
            let Some(parameter) = self.body.parameters.get(position).copied() else {
                continue;
            };
            let Some(parts) = self.parts.get(&parameter).cloned() else {
                continue;
            };
            // A debugger would show the value of the first round, so it does not show this one.
            let input = self.body.variables.alloc(Variable {
                name: format!("_{}", self.body.variables[parameter].name),
                is_mutable: false,
                holds: Holds::Value,
                ..self.body.variables[parameter].clone()
            });
            if let Some(parameter) = self.body.parameters.get_mut(position) {
                *parameter = input;
            }
            steps.extend(self.taken_apart(&parts, input));
        }
        if !steps.is_empty() {
            self.body.value = self.body.expressions.alloc(Expr::Block {
                steps: steps.into(),
                value: self.body.value,
            });
        }
    }

    /// `state.0`, and `let (all, sum) = state`.
    fn parts_read(&mut self, id: ExprId) {
        let whole = |body: &Body, value: ExprId| {
            let Expr::Variable(variable) = body.expressions[value] else {
                return None;
            };
            self.parts.get(&variable)
        };
        if let Expr::Element { value, position } = self.body.expressions[id]
            && let Some(part) = whole(self.body, value).and_then(|parts| parts.get(position))
        {
            self.body.expressions[id] = Expr::Variable(*part);
            return;
        }
        let Expr::Block { steps, value } = &self.body.expressions[id] else {
            return;
        };
        let (steps, value) = (steps.clone(), *value);
        let mut longer = Vec::new();
        for step in &steps {
            if let Pattern::Tuple(patterns) = &self.body.patterns[step.pattern]
                && let Some(parts) = whole(self.body, step.value)
            {
                let patterns = patterns.clone();
                for (pattern, part) in patterns.iter().zip(parts) {
                    let read = self.body.expressions.alloc(Expr::Variable(*part));
                    self.body.places.same(read, step.value);
                    longer.push(Step {
                        pattern: *pattern,
                        value: read,
                    });
                }
            } else {
                longer.push(*step);
            }
        }
        if longer.len() != steps.len() {
            self.body.expressions[id] = Expr::Block {
                steps: longer.into(),
                value,
            };
        }
    }

    /// Gives the parts their first values and their new ones. The steps for this come into the block that is there,
    /// so that `let (all, sum) = state` before them stays in the same one.
    fn changes(&mut self, id: ExprId) {
        if let Some(steps) = self.changed(id) {
            self.body.expressions[id] = Expr::Block {
                steps: steps.into(),
                value: self.unit(),
            };
            return;
        }
        let Expr::Block { steps, value } = self.body.expressions[id].clone() else {
            return;
        };
        let mut has_new = false;
        let mut longer = Vec::new();
        for step in &steps {
            let new = self.declared(*step);
            let new = new.or_else(|| self.changed(step.value));
            has_new |= new.is_some();
            longer.extend(new.unwrap_or_else(|| vec![*step]));
        }
        let last = self.changed(value);
        if !has_new && last.is_none() {
            return;
        }
        let value = if last.is_some() { self.unit() } else { value };
        longer.extend(last.into_iter().flatten());
        self.body.expressions[id] = Expr::Block {
            steps: longer.into(),
            value,
        };
    }

    fn unit(&mut self) -> ExprId {
        let unit = Expr::Literal(Literal::Unit);
        self.body.expressions.alloc(unit)
    }

    /// The steps for `state = (a, b)`.
    fn changed(&mut self, id: ExprId) -> Option<Vec<Step>> {
        let Expr::Assign { variable, value } = self.body.expressions[id] else {
            return None;
        };
        let parts = self.parts.get(&variable)?;
        let Expr::Tuple(values) = &self.body.expressions[value] else {
            return None;
        };
        let values: Vec<_> = parts.iter().copied().zip(values.iter().copied()).collect();
        Some(together::changes(self.body, &values, Some(variable)))
    }

    /// The steps for `let mut state = value`.
    fn declared(&mut self, step: Step) -> Option<Vec<Step>> {
        let Pattern::Variable(variable, None) = self.body.patterns[step.pattern] else {
            return None;
        };
        let parts = self.parts.get(&variable)?.clone();
        if let Expr::Tuple(values) = self.body.expressions[step.value].clone() {
            let values = parts.iter().zip(&values);
            let steps = values.map(|(part, value)| together::step(self.body, *part, *value));
            return Some(steps.collect());
        }
        let whole = Variable {
            name: "_tuple".to_owned(),
            is_mutable: false,
            holds: Holds::Value,
            ..self.body.variables[variable].clone()
        };
        let whole = self.body.variables.alloc(whole);
        let mut steps = vec![together::step(self.body, whole, step.value)];
        steps.extend(self.taken_apart(&parts, whole));
        Some(steps)
    }

    /// `let mut state.0 = whole.0`, and so on.
    fn taken_apart(&mut self, parts: &[VariableId], whole: VariableId) -> Vec<Step> {
        let mut steps = Vec::new();
        for (position, part) in parts.iter().enumerate() {
            let value = self.body.expressions.alloc(Expr::Variable(whole));
            let element = Expr::Element { value, position };
            let element = self.body.expressions.alloc(element);
            steps.push(together::step(self.body, *part, element));
        }
        steps
    }
}
