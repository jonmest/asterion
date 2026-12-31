//! The changes of arrays in a loop or a clause that the compiler cannot make in place, and why
//! (EXP-07).
//!
//! The program is right either way, but each step copies the whole array, so a loop takes time that
//! grows with the square of the length. This only reads what the pass decided: it changes nothing.

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::in_place::refusals::added::{self, Added};
use crate::in_place::refusals::natively::{self, Held, Natively, Shared};
use crate::in_place::refusals::{reasons, recursive};
use crate::in_place::tree::Reach;
use crate::in_place::variables::{Code, Plan};
use crate::tree::{Body, Expr, ExprId, Handler, VariableId};
use crate::ty::TypeDeclaration;

/// What a target may keep for a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// Its value.
    Value,
    /// The place that its value was read from, a variable or a part of it, in a step that changes
    /// arrays in place (EXP-07). Nothing changes what it reads there while it is used, and only code
    /// that runs where it is written uses it. So a target that counts references can read the place
    /// each time and keep no second reference. For other targets it is a variable like any other.
    Place,
    /// Its value, which is the state of a loop of the library that a closure makes a new one of in each
    /// round, as in `fold`, or a parameter of a function that ends by calling itself. For all targets it is a
    /// variable like any other.
    State,
}

/// A change of an array that copies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The function with the change.
    pub function: ItemId,
    /// The assignment that gives the variable its new array, in the body of the function.
    pub assign: ExprId,
    /// The variable with the array.
    pub variable: VariableId,
    /// Why it is not in place.
    pub reason: Reason,
    /// The loop or clause that repeats the change, if there is one.
    pub around: Option<Around>,
    /// What it does in a native program.
    pub natively: Natively,
}

/// Code that runs the same change again and again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Around {
    /// The loop, or the code of the clause.
    pub expr: ExprId,
    /// The loop, or the `handle` with the clause, which contains the other changes that matter.
    pub scope: ExprId,
    /// Which of the two it is.
    pub repeat: Repeat,
    /// Whether the array can grow from one round to the next: the variable is declared outside of
    /// it, and the code of the loop or handler does not also shorten or replace the array, as the
    /// code of a stack does. An array that each round makes new stays small.
    pub grows: bool,
}

/// What repeats a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeat {
    /// `for`, `while`, or `loop`.
    Loop,
    /// A clause of a handler, which runs for each operation.
    Clause,
}

/// Why a change of an array copies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The compiler cannot follow every read and change of the variable.
    Untracked,
    /// The array is in a variant that a `match` takes apart.
    InVariant,
    /// The array is more than one level inside records and arrays.
    TooDeep,
    /// The position of the element is a `mut` variable that can change during the step.
    PositionChanges(VariableId),
    /// The position of the element is calculated in the change.
    PositionComputed,
    /// The new record is made from an element at another position.
    TwoPositions,
    /// The new value is computed by something that can change the variable.
    CallBetween,
    /// The change is made to the result of another change.
    Chained,
    /// Another field of the new record is calculated after the change, and could fail.
    FailsAfter,
    /// The change is in place, but a read in the same loop or clause gives the array away, so the
    /// next change copies it.
    GivenAway(ExprId),
    /// A function of the program makes the change: the caller still has the array then, so it copies.
    InFunction(ItemId),
    /// The function calls itself with the array that it changed, or changes what such a call gives. This is that
    /// call. Nothing is around the change then.
    CallsItself(ExprId),
    /// None of the above.
    Other,
}

/// A variable, and the code that changes it again and again. A long loop has thousands of its changes, and what is
/// known about the two is the same for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Changing {
    variable: VariableId,
    by: ExprId,
}

/// Whether a loop or handler makes the array of a variable shorter.
type Shortened = UnorderedMap<Changing, bool>;

/// The changes of arrays in a body that copy them, and what repeats each.
pub(in crate::in_place) fn of(
    code: &Code<'_>,
    plan: &Plan,
    types: &[TypeDeclaration],
    function: ItemId,
) -> Vec<Refusal> {
    let mut found = Vec::new();
    let mut planned = UnorderedSet::default();
    for change in &plan.changes {
        planned.insert(change.call);
    }
    let bindings = reasons::Bindings::of(code);
    let mut shortened = Shortened::default();
    let mut shared = Shared::default();
    let mut kept = Vec::new();
    for assign in code.tree.all() {
        let Expr::Assign { variable, value } = code.body.expressions[*assign] else {
            continue;
        };
        let calls = bindings.changes_of(code, variable, value);
        let unplanned = calls.iter().filter(|call| !planned.contains(&call.call));
        let added = added::by(code, types, unplanned.clone().map(|call| call.call));
        let is_element = unplanned.clone().any(reasons::Found::comes_from_element);
        let held = is_element.then_some(Held::Longer);
        let reasons = unplanned.map(|call| reasons::why(code, &bindings, (variable, value), call));
        let Some(reason) = first_known(reasons) else {
            let around = around(code, &bindings, &mut shortened, *assign);
            kept.extend(around.filter(|_| !calls.is_empty()).map(|around| Kept {
                assign: *assign,
                variable,
                around,
                added: added::by(code, types, calls.iter().map(|call| call.call)),
            }));
            continue;
        };
        let held = held.unwrap_or_else(|| shared.held(code, variable));
        found.push(Refusal {
            function,
            assign: *assign,
            variable,
            reason,
            around: around(code, &bindings, &mut shortened, *assign),
            natively: natively::of(held, reason, added),
        });
    }
    let copies = later_copies(code, plan, function, &found, &kept);
    found.extend(copies);
    // One reason is enough for a function that also has a loop with such a call.
    let is_said = found.iter().any(Refusal::is_worth_saying);
    if !is_said {
        found.extend(recursive::of(code, function));
    }
    found
}

/// A change in place that something repeats.
struct Kept {
    assign: ExprId,
    variable: VariableId,
    around: Around,
    /// What the elements are if the change only adds some.
    added: Option<Added>,
}

/// The changes in place of which the next one copies, because a read in the same loop or clause gives the array away.
fn later_copies(
    code: &Code<'_>,
    plan: &Plan,
    function: ItemId,
    found: &[Refusal],
    kept: &[Kept],
) -> Vec<Refusal> {
    let refused: Vec<ExprId> = found.iter().map(|refusal| refusal.assign).collect();
    // What each variable gives away is the same for all of its changes in a loop.
    let mut given = UnorderedMap::default();
    let mut copies = Vec::new();
    for change in kept {
        let (variable, around) = (change.variable, change.around);
        let key = Changing {
            variable,
            by: around.expr,
        };
        if given.get(&key).is_none() {
            given.insert(key, given_away(code, plan, variable, around, &refused));
        }
        let read = given.get(&key).copied().flatten();
        copies.extend(read.map(|read| {
            let reason = Reason::GivenAway(read);
            Refusal {
                function,
                assign: change.assign,
                variable,
                reason,
                around: Some(around),
                natively: natively::of(Held::Longer, reason, change.added.clone()),
            }
        }));
    }
    copies
}

/// The first reason that says something, or `Other` if none does. `None` without any.
fn first_known(reasons: impl Iterator<Item = Reason>) -> Option<Reason> {
    let mut reasons = reasons.peekable();
    let first = reasons.peek().copied()?;
    let known = reasons.find(|reason| *reason != Reason::Other);
    Some(known.unwrap_or(first))
}

impl Refusal {
    /// Whether the change copies an array that grows, and what to do about it is known.
    #[must_use]
    pub fn is_worth_saying(&self) -> bool {
        let repeats = self.around.is_some_and(|around| around.grows);
        (repeats && self.reason != Reason::Other) || matches!(self.reason, Reason::CallsItself(_))
    }
}

impl Body {
    /// Whether a change of an array in it can be a [`Refusal`] around which something repeats: it has
    /// an assignment, and a loop or the clauses of a handler.
    #[must_use]
    pub fn can_repeat_changes(&self) -> bool {
        let has = |is_it: fn(&Expr) -> bool| self.expressions.iter().any(|(_, expr)| is_it(expr));
        has(|expr| matches!(expr, Expr::Assign { .. }))
            && has(|expr| matches!(expr, Expr::Loop { .. } | Expr::Handle { .. }))
    }
}

/// The loop or clause that repeats a change. One where the array can grow comes first.
fn around(
    code: &Code<'_>,
    bindings: &reasons::Bindings,
    shortened: &mut Shortened,
    assign: ExprId,
) -> Option<Around> {
    let Expr::Assign { variable, .. } = code.body.expressions[assign] else {
        return None;
    };
    let block = code.declared_in(variable);
    let mut repeats = Vec::new();
    let mut expr = assign;
    while let Some(link) = code.tree.link(expr) {
        let parent = link.expr;
        let repeat = repeating(code, parent, expr);
        if link.reach == Reach::Later && repeat.is_none() {
            break;
        }
        if let Some((repeated, scope, repeat)) = repeat {
            let outside = |outer: ExprId| outer != scope && code.is_inside(scope, outer);
            let is_outside = block.is_none_or(outside);
            let mut shortens = || {
                let key = Changing {
                    variable,
                    by: scope,
                };
                if let Some(known) = shortened.get(&key) {
                    return *known;
                }
                let shortens = reasons::shortens(code, bindings, variable, scope);
                shortened.insert(key, shortens);
                shortens
            };
            repeats.push(Around {
                expr: repeated,
                scope,
                repeat,
                grows: is_outside && !shortens(),
            });
        }
        expr = parent;
    }
    repeats
        .iter()
        .find(|around| around.grows)
        .or(repeats.first())
        .copied()
}

/// The code that repeats, the loop or handler around it, and which it is, if `expr` in `parent`
/// runs again and again.
fn repeating(code: &Code<'_>, parent: ExprId, expr: ExprId) -> Option<(ExprId, ExprId, Repeat)> {
    let around = &code.body.expressions[parent];
    if let Expr::Loop { .. } = around {
        return Some((parent, parent, Repeat::Loop));
    }
    if let Expr::Handle { handlers, .. } = around
        && is_clause(handlers, expr)
    {
        return Some((expr, parent, Repeat::Clause));
    }
    None
}

fn is_clause(handlers: &[Handler], expr: ExprId) -> bool {
    let mut clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
    clauses.any(|clause| clause.value == expr)
}

/// A read in the same loop or clause that gives the variable's array away, other than to leave
/// the loop or clause, or in a change that is already reported.
fn given_away(
    code: &Code<'_>,
    plan: &Plan,
    variable: VariableId,
    around: Around,
    refused: &[ExprId],
) -> Option<ExprId> {
    if !around.grows {
        return None;
    }
    let mut reads: UnorderedMap<ExprId, VariableId> = UnorderedMap::default();
    for read in &plan.shared {
        if let Expr::Variable(read_variable) = code.body.expressions[*read] {
            reads.insert(*read, read_variable);
        }
    }
    for sharing in &plan.sharings {
        reads.insert(sharing.read, sharing.variable);
    }
    let is_refused = |read: ExprId| refused.iter().any(|assign| code.is_inside(read, *assign));
    let all = code.tree.all().iter().copied();
    let mut gives = all.filter(|read| reads.get(read) == Some(&variable));
    gives.find(|read| {
        code.is_inside(*read, around.expr) && !is_refused(*read) && !leaves(code, *read, around)
    })
}

/// Whether the code that a read is in goes on to leave the loop or function: it is in a `return`,
/// or a block with one after it.
fn leaves(code: &Code<'_>, read: ExprId, around: Around) -> bool {
    let is_leaving = |expr: ExprId| {
        matches!(
            code.body.expressions[expr],
            Expr::Return(_) | Expr::Break(_) | Expr::Panic(_)
        )
    };
    let mut expr = read;
    while expr != around.expr {
        if is_leaving(expr) {
            return true;
        }
        let Some(parent) = code.tree.parent(expr) else {
            return false;
        };
        if let Expr::Block { steps, value } = &code.body.expressions[parent] {
            let position = steps.iter().position(|step| step.value == expr);
            let after = position.map_or(0, |at| at + 1);
            let later = steps.iter().skip(after).map(|step| step.value);
            if later.chain([*value]).any(is_leaving) && position.is_some() {
                return true;
            }
        }
        expr = parent;
    }
    false
}
