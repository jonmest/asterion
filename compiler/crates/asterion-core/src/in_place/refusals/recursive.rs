//! Functions that call themselves with an array that they change, as `visit` does in
//! `visit(right, visit(left, all).push(value))` over a tree (EXP-07).
//!
//! Each call has the array from another one, which could still need it, so each change copies all of it. A call
//! that ends the function is a loop by now (`whole::rounds`), and copies nothing.
//!
//! Nothing is said if the function needs the old array as well, as a search does that tries one way after the
//! other: `longest(left, path.push(value))` and then `longest(right, path.push(value))`.

use asterion_span::{ItemId, UnorderedSet};

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::in_place::branches;
use crate::in_place::refusals::found::{Reason, Refusal};
use crate::in_place::refusals::natively::Natively;
use crate::in_place::tree::{self, Reach};
use crate::in_place::variables::Code;
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, Step, VariableId};
use crate::ty::Ty;

/// The first change of such an array in a function, if there is one.
pub(super) fn of(code: &Code<'_>, function: ItemId) -> Option<Refusal> {
    let calls = calls_of(code.body, function);
    if calls.is_empty() {
        return None;
    }
    let parameters = code.body.parameters.iter().enumerate();
    let mut found = parameters.filter_map(|(position, parameter)| {
        // One that only goes from call to call, such as a setting, is no part of what they give back.
        if !Given::new(code, &[], position, *parameter).is_returned() {
            return None;
        }
        let given = Given::new(code, &calls, position, *parameter);
        let (change, call) = given.repeated()?;
        Some(Refusal {
            function,
            assign: change,
            variable: *parameter,
            reason: Reason::CallsItself(call),
            around: None,
            natively: Natively::InPlace,
        })
    });
    found.next()
}

impl Body {
    /// Whether the body of a function calls that function other than at its end, with something that can have an
    /// array in it.
    #[must_use]
    pub fn calls_itself_with_more(&self, function: ItemId) -> bool {
        let can_have = |parameter: &VariableId| {
            matches!(
                self.variables[*parameter].ty,
                Ty::Array(_) | Ty::Named { .. }
            )
        };
        self.parameters.iter().any(can_have)
            && calls_of(self, function).len() > self.tail_calls(function).len()
    }
}

/// The calls of a function in its own body.
fn calls_of(body: &Body, function: ItemId) -> Vec<ExprId> {
    let all = body.expressions.iter();
    let calls = all.filter(
        |(_, expr)| matches!(expr, Expr::Call { used, .. } if used.function == function && used.member.is_none()),
    );
    calls.map(|(id, _)| id).collect()
}

/// What happened on one way through the code of a function.
#[derive(Clone, Default)]
struct Way {
    /// The variables that gave their array to something that keeps it since they got their value.
    used: Vec<VariableId>,
    /// How often the function calls itself with the array.
    calls: usize,
    /// Whether the array is changed.
    is_changed: bool,
}

/// The ways through the code up to a place.
struct Ways {
    /// `None` after code that leaves the function or the round.
    way: Option<Way>,
    /// Whether the function changes the array and calls itself on one way, so that each call copies it.
    repeats: bool,
}

/// The array of one parameter on its way through a function and the calls of itself.
struct Given<'code> {
    code: &'code Code<'code>,
    /// The calls of the function itself.
    calls: &'code [ExprId],
    position: usize,
    /// The variables that have the array, or a record with it.
    variables: UnorderedSet<VariableId>,
}

impl<'code> Given<'code> {
    fn new(
        code: &'code Code<'code>,
        calls: &'code [ExprId],
        position: usize,
        parameter: VariableId,
    ) -> Self {
        let mut variables = UnorderedSet::default();
        variables.insert(parameter);
        let mut given = Self {
            code,
            calls,
            position,
            variables,
        };
        let steps = steps(code);
        let mut has_grown = true;
        while has_grown {
            has_grown = false;
            for (variable, value) in &steps {
                if !given.variables.contains(variable) && given.has(*value) {
                    given.variables.insert(*variable);
                    has_grown = true;
                }
            }
        }
        given
    }

    /// A change of the array, and a call of the function itself that gives it or its result on.
    fn repeated(&self) -> Option<(ExprId, ExprId)> {
        let all = self.code.tree.all().iter().copied();
        let own: Vec<ExprId> = all.filter(|id| self.has(*id)).collect();
        let call = own.iter().find(|id| self.calls.contains(id))?;
        let change = own.iter().find(|id| {
            let changed = self.changed(**id);
            changed.is_some() && self.code.runs_here(**id, self.code.body.value)
        })?;
        self.is_repeated_and_kept_once().then_some((*change, *call))
    }

    /// Whether the value of an expression is the array, a changed one, or a record with it.
    fn has(&self, id: ExprId) -> bool {
        let body = self.code.body;
        if let Some(array) = self.changed(id) {
            return self.has(array);
        }
        if let Some(fields) = branches::new_record(body, id) {
            return fields.iter().any(|field| self.has(field.value));
        }
        let expr = &body.expressions[id];
        if let Expr::Variable(variable) = expr {
            return self.variables.contains(variable);
        }
        if let Expr::Field { value, .. } | Expr::Block { value, .. } = expr {
            return self.has(*value);
        }
        if let Expr::Match { arms, .. } = expr {
            return arms.iter().any(|arm| self.has(arm.value));
        }
        let argument = self.given(id);
        argument.is_some_and(|argument| self.has(argument))
    }

    /// What a call of the function itself gives the parameter.
    fn given(&self, call: ExprId) -> Option<ExprId> {
        let Expr::Call { arguments, .. } = &self.code.body.expressions[call] else {
            return None;
        };
        let arguments = self.calls.contains(&call).then_some(arguments)?;
        arguments.get(self.position).copied()
    }

    /// The array that a change copies which does not make it shorter. A map copies only a few of its nodes, and a
    /// text is copied faster than anybody notices.
    fn changed(&self, id: ExprId) -> Option<ExprId> {
        let library = self.code.library;
        // A function of the program that makes the change.
        if let Some((copied, array)) = library.copying(self.code.body, id) {
            return (!copied.takes && !self.calls.contains(&id)).then_some(array);
        }
        let changing = library.changing(self.code.body, id)?;
        let grows = matches!(
            changing.owned,
            BuiltIn::ArrayPushOwned
                | BuiltIn::ArrayWithOwned
                | BuiltIn::ArrayConcatOwned
                | BuiltIn::Collection(CollectionOperation::ArrayInsertOwned)
        );
        grows.then_some(changing.array)
    }

    /// Whether the function gives the array back.
    fn is_returned(&self) -> bool {
        let body = self.code.body;
        let is_returned =
            |id: &ExprId| matches!(body.expressions[*id], Expr::Return(value) if self.has(value));
        self.has(body.value) || self.code.tree.all().iter().any(is_returned)
    }

    /// Whether the change happens again and again, and nothing needs an array after it was given on, so that a program
    /// could do without the copies.
    fn is_repeated_and_kept_once(&self) -> bool {
        let mut ways = Ways {
            way: Some(Way::default()),
            repeats: false,
        };
        self.follow(self.code.body.value, &mut ways) && ways.repeats
    }

    /// Follows the code in the order in which it runs. `false` if a variable gives its array on twice.
    fn follow(&self, id: ExprId, ways: &mut Ways) -> bool {
        let body = self.code.body;
        let expr = &body.expressions[id];
        if let Expr::Match { value, arms } = expr {
            if !self.follow(*value, ways) {
                return false;
            }
            let before = ways.way.take();
            let mut after = None;
            for arm in arms {
                ways.way.clone_from(&before);
                let mut parts = arm.condition.into_iter().chain([arm.value]);
                if !parts.all(|part| self.follow(part, ways)) {
                    return false;
                }
                after = join(after, ways.way.take());
            }
            ways.way = after;
            return true;
        }
        for child in tree::children(expr) {
            let is_once = match child.reach {
                Reach::Here => self.follow(child.expr, ways),
                Reach::Later => !self.is_read_in(child.expr),
            };
            if !is_once {
                return false;
            }
        }
        // The next round of a loop finds what the first one did. The loop that stands for calls at the end of the
        // function gives the variable a new value in each round.
        if let Expr::Loop { body: round, .. } = expr
            && id != body.value
            && !self.follow(*round, ways)
        {
            return false;
        }
        let Some(way) = &mut ways.way else {
            return true;
        };
        let is_once = self.happens(id, way);
        ways.repeats |= way.calls > 1 || (way.calls > 0 && way.is_changed);
        if let Expr::Return(_) | Expr::Break(_) | Expr::Continue(_) | Expr::Panic(_) = expr {
            ways.way = None;
        }
        is_once
    }

    /// Notes what an expression does with the array, after what is inside of it. `false` if its variable gave it to
    /// something else before.
    fn happens(&self, id: ExprId, way: &mut Way) -> bool {
        let body = self.code.body;
        // The loop around all of the code stands for calls at the end.
        let again =
            |around| matches!(body.expressions[body.value], Expr::Loop { id, .. } if id == around);
        let calls = if let Expr::Continue(around) = &body.expressions[id] {
            again(*around)
        } else {
            self.given(id).is_some() && self.has(id)
        };
        way.calls += usize::from(calls);
        way.is_changed |= self.changed(id).is_some() && self.has(id);
        if let Expr::Assign { variable, .. } = &body.expressions[id] {
            way.used.retain(|used| used != variable);
        }
        if !self.is_given_on(id) {
            return true;
        }
        let Expr::Variable(variable) = tree::root(body, id) else {
            return true;
        };
        let is_first = !way.used.contains(variable);
        way.used.push(*variable);
        is_first
    }

    /// Whether an expression reads the array from a variable, and what is around it keeps it.
    fn is_given_on(&self, id: ExprId) -> bool {
        let body = self.code.body;
        if !tree::is_read(body, id) || !self.has(id) {
            return false;
        }
        let Some(parent) = self.code.tree.parent(id) else {
            return true;
        };
        let around = &body.expressions[parent];
        // Reading a field that the new record takes over as it is gives on no array that changes.
        let is_all = matches!(body.expressions[id], Expr::Variable(_));
        self.changed(parent) == Some(id)
            || self.given(parent) == Some(id)
            || (is_all && matches!(around, Expr::Create { .. }))
            || matches!(
                around,
                Expr::Block { .. } | Expr::Match { .. } | Expr::Assign { .. } | Expr::Return(_)
            )
    }

    fn is_read_in(&self, code: ExprId) -> bool {
        let mut left = vec![code];
        while let Some(id) = left.pop() {
            let expr = &self.code.body.expressions[id];
            if matches!(expr, Expr::Variable(variable) if self.variables.contains(variable)) {
                return true;
            }
            left.extend(tree::children(expr).iter().map(|child| child.expr));
        }
        false
    }
}

/// What can have happened after one of two ways.
fn join(one: Option<Way>, other: Option<Way>) -> Option<Way> {
    let (Some(one), Some(other)) = (&one, &other) else {
        return one.or(other);
    };
    Some(Way {
        used: one.used.iter().chain(&other.used).copied().collect(),
        calls: one.calls.max(other.calls),
        is_changed: one.is_changed || other.is_changed,
    })
}

/// Each value that a step or an assignment gives a variable.
fn steps(code: &Code<'_>) -> Vec<(VariableId, ExprId)> {
    let body = code.body;
    let named = |step: &Step| {
        let Pattern::Variable(variable, None) = body.patterns[step.pattern] else {
            return None;
        };
        Some((variable, step.value))
    };
    let mut found = Vec::new();
    for id in code.tree.all() {
        if let Expr::Assign { variable, value } = &body.expressions[*id] {
            found.push((*variable, *value));
        }
        if let Expr::Block { steps, .. } = &body.expressions[*id] {
            found.extend(steps.iter().filter_map(named));
        }
    }
    found
}
