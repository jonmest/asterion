//! Several changes of an array in one step (EXP-07).
//!
//! `items = items.push(x).push(y)` changes the result of a change, and nothing says that the variable is the
//! only one that has it. So these become steps that the rest of this pass knows:
//! - `items.push(x).push(y)` is `items.concat([x, y])`, wherever it is.
//! - `items = items.take(n).push(x)` gives the variable two values, one after the other. What the second
//!   change needs is calculated before the first one, so that nothing can fail in between.
//! - `text = "${text}${more}"` is a change of the text that this pass knows.

use std::mem;

use asterion_span::UnorderedMap;

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::in_place::branches;
use crate::in_place::exits;
use crate::in_place::library::Library;
use crate::in_place::refusals::Holds;
use crate::in_place::tree::{self, Tree};
use crate::in_place::users::Region;
use crate::in_place::variables::Code;
use crate::pattern::Pattern;
use crate::tree::{Body, Effects, Expr, ExprId, Step, Variable, VariableId};
use crate::ty::{Integer, Ty};

/// What a change puts at the end of an array.
#[derive(Clone, Copy)]
enum Added {
    One(ExprId),
    Several(ExprId),
}

/// Writes each `items.push(x).push(y)`, and those with `concat`, as one `concat`.
pub(super) fn join(body: &mut Body, library: &Library) {
    let adds = |body: &Body, id: ExprId| added(body, library, id).map(|(array, _)| array);
    let is_chain = |id| adds(body, id).is_some_and(|array| adds(body, array).is_some());
    if !body.expressions.iter().any(|(id, _)| is_chain(id)) {
        return;
    }
    let tree = Tree::of(body);
    for id in tree.all() {
        // The changes inside of a longer chain are a part of that.
        let around = tree.parent(*id).filter(|_| !tree.is_repeated(*id));
        if around.is_some_and(|around| adds(body, around) == Some(*id)) {
            continue;
        }
        let mut parts = Vec::new();
        let mut array = *id;
        while let Some((inner, part)) = added(body, library, array)
            && (array == *id || !tree.is_repeated(array))
        {
            parts.push(part);
            array = inner;
        }
        if parts.len() > 1
            && let Some(ty) = array_type(body, *id)
        {
            parts.reverse();
            let others = together(body, &parts, &ty);
            body.expressions[*id] = concat(array, others);
        }
    }
}

/// The array that a call puts something at the end of, and what.
fn added(body: &Body, library: &Library, call: ExprId) -> Option<(ExprId, Added)> {
    let (function, [array, added]) = library.runs(body, call)? else {
        return None;
    };
    let part = if function == BuiltIn::ArrayPush {
        Added::One(*added)
    } else if function == BuiltIn::ArrayConcat {
        Added::Several(*added)
    } else {
        return None;
    };
    Some((*array, part))
}

/// The type of the array that a call of `push` or `concat` gives.
fn array_type(body: &Body, call: ExprId) -> Option<Ty> {
    let Expr::Call { used, .. } = &body.expressions[call] else {
        return None;
    };
    let element = used.types.first()?.clone();
    Some(Ty::Array(Box::new(element)))
}

fn concat(array: ExprId, others: ExprId) -> Expr {
    Expr::BuiltIn {
        function: BuiltIn::ArrayConcat,
        arguments: [array, others].into(),
        effects: Effects::none(),
    }
}

/// An array with all that is added, in this order.
fn together(body: &mut Body, parts: &[Added], ty: &Ty) -> ExprId {
    let mut elements = Vec::new();
    let mut before = None;
    for part in parts {
        match part {
            Added::One(item) => elements.push(*item),
            Added::Several(others) => {
                if !elements.is_empty() {
                    before = Some(with_elements(body, before, &mut elements, ty));
                }
                before = Some(match before {
                    Some(before) => body.expressions.alloc(concat(before, *others)),
                    None => *others,
                });
            }
        }
    }
    match before {
        Some(before) if elements.is_empty() => before,
        before => with_elements(body, before, &mut elements, ty),
    }
}

/// An array and these elements after it, which are taken.
fn with_elements(
    body: &mut Body,
    before: Option<ExprId>,
    elements: &mut Vec<ExprId>,
    ty: &Ty,
) -> ExprId {
    let array = body.expressions.alloc(Expr::Array {
        ty: ty.clone(),
        elements: mem::take(elements).into(),
    });
    match before {
        Some(before) => body.expressions.alloc(concat(before, array)),
        None => array,
    }
}

/// Writes a new value of a variable, or of a field of it, that is its old text with something after it as
/// [`CollectionOperation::TextAppend`], which this pass knows (TYP-92).
pub(super) fn append_texts(body: &mut Body) {
    let ids: Vec<ExprId> = body.expressions.iter().map(|(id, _)| id).collect();
    for id in ids {
        if let Expr::Assign { variable, value } = body.expressions[id] {
            let mut left = vec![value];
            while let Some(value) = left.pop() {
                match branches::new_record(body, value) {
                    Some(fields) => left.extend(fields.iter().map(|field| field.value)),
                    None => append_text(body, variable, value),
                }
            }
        }
    }
}

fn append_text(body: &mut Body, variable: VariableId, id: ExprId) {
    let Expr::Join(parts) = &body.expressions[id] else {
        return;
    };
    let (Some((&first, more)), parts) = (parts.split_first(), parts.len()) else {
        return;
    };
    if tree::root(body, first) != &Expr::Variable(variable) || parts < 2 {
        return;
    }
    let more = match *more {
        [one] => one,
        ref several => {
            let several = Expr::Join(several.into());
            body.expressions.alloc(several)
        }
    };
    body.expressions[id] = Expr::BuiltIn {
        function: BuiltIn::Collection(CollectionOperation::TextAppend),
        arguments: [first, more].into(),
        effects: Effects::none(),
    };
}

/// Takes the changes of a step apart that `join` left, and gives the steps that come before each one.
pub(super) fn apart(body: &mut Body, library: &Library) -> UnorderedMap<ExprId, Vec<Step>> {
    let mut steps = UnorderedMap::default();
    for chain in chains(body, library) {
        let before = chain.apart(body);
        steps.insert(chain.assign, before);
    }
    steps
}

/// A step that gives a variable the result of several changes of its array.
struct Chain {
    assign: ExprId,
    variable: VariableId,
    element: Ty,
    /// The calls and what they run, the first change first.
    calls: Vec<(ExprId, BuiltIn)>,
}

fn chains(body: &Body, library: &Library) -> Vec<Chain> {
    let next = |call| {
        library
            .runs(body, call)
            .filter(|(function, _)| never_fails(*function))
    };
    let starts = |call| {
        next(call)
            .and_then(|(_, arguments)| next(*arguments.first()?))
            .is_some()
    };
    let mut all = body.expressions.iter();
    if !all.any(|(_, expr)| matches!(expr, Expr::Assign { value, .. } if starts(*value))) {
        return Vec::new();
    }
    let code = Code::new(body, library);
    let mut found = Vec::new();
    for assign in code.tree.all() {
        let Expr::Assign { variable, value } = body.expressions[*assign] else {
            continue;
        };
        let mut calls = Vec::new();
        let mut array = value;
        while let Some((function, [inner, _])) = next(array)
            && !code.tree.is_repeated(array)
        {
            calls.push((array, function));
            array = *inner;
        }
        let Ty::Array(element) = &body.variables[variable].ty else {
            continue;
        };
        let may_change = |region: Region<'_>| region.may_change(value, None);
        if calls.len() > 1
            && body.expressions[array] == Expr::Variable(variable)
            && !code.tree.is_repeated(*assign)
            && !code.region(variable).is_none_or(may_change)
        {
            calls.reverse();
            found.push(Chain {
                assign: *assign,
                variable,
                element: (**element).clone(),
                calls,
            });
        }
    }
    found
}

/// Whether a change of an array works for all arguments.
fn never_fails(function: BuiltIn) -> bool {
    matches!(
        function,
        BuiltIn::ArrayPush | BuiltIn::ArrayConcat | BuiltIn::ArrayTake
    )
}

impl Chain {
    /// Leaves the last change in the step, and gives what comes before it: the arguments, and then the
    /// other changes.
    fn apart(&self, body: &mut Body) -> Vec<Step> {
        let mut steps = Vec::new();
        let mut changes = Vec::new();
        for (at, (call, function)) in self.calls.iter().enumerate() {
            let mut expr = body.expressions[*call].clone();
            let (Expr::Call { arguments, .. } | Expr::BuiltIn { arguments, .. }) = &mut expr else {
                continue;
            };
            let [array, argument] = arguments.as_mut() else {
                continue;
            };
            if at > 0 {
                *array = body.expressions.alloc(Expr::Variable(self.variable));
            }
            if !exits::is_constant(body, *argument) {
                let kept = body.variables.alloc(Variable {
                    name: "added".to_owned(),
                    ty: self.argument_type(*function),
                    is_mutable: false,
                    holds: Holds::Value,
                });
                steps.push(Step {
                    pattern: body.patterns.alloc(Pattern::Variable(kept, None)),
                    value: *argument,
                });
                *argument = body.expressions.alloc(Expr::Variable(kept));
            }
            body.expressions[*call] = expr;
            changes.push(*call);
        }
        // The step has the call of the last change as its value.
        let last = changes.pop();
        for value in changes {
            let assign = Expr::Assign {
                variable: self.variable,
                value,
            };
            steps.push(Step {
                pattern: body.patterns.alloc(Pattern::Any),
                value: body.expressions.alloc(assign),
            });
        }
        debug_assert_eq!(last, self.calls.last().map(|(call, _)| *call));
        steps
    }

    /// The type of what a change needs besides the array.
    fn argument_type(&self, function: BuiltIn) -> Ty {
        if function == BuiltIn::ArrayPush {
            self.element.clone()
        } else if function == BuiltIn::ArrayTake {
            Ty::Integer(Integer::Usize)
        } else {
            Ty::Array(Box::new(self.element.clone()))
        }
    }
}
