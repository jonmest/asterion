//! The functions whose code goes into a step that calls them, and the steps that do.

use std::borrow::Cow;

use asterion_span::{ItemId, UnorderedMap};

use crate::copies::Inside;
use crate::in_place::inlined::holds;
use crate::in_place::inlined::splice::{self, Splice};
use crate::in_place::library::Library;
use crate::in_place::tree;
use crate::in_place::variables::Code;
use crate::in_place::{branches, chains, exits};
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, Function, Step, VariableId};

/// How often the pass looks for more calls: another field of the same record can have one, and a function
/// that was put in can call another one.
const ROUNDS: usize = 8;

/// How many expressions the code of a function can have to be put into each step that calls it. `insert` of a
/// map has 10, and `add_header` 16.
const MOST: usize = 64;

/// The functions of the library that change a parameter.
pub(in crate::in_place) struct Changers {
    functions: UnorderedMap<ItemId, Changer>,
}

struct Changer {
    function: Function,
    /// The position of the parameter that it changes.
    changed: usize,
}

/// A call in a step that gives a variable another value.
struct Found {
    assign: ExprId,
    call: ExprId,
}

impl Changers {
    pub(in crate::in_place) fn new(functions: &[Function], library: &Library) -> Self {
        let mut found = Self {
            functions: UnorderedMap::default(),
        };
        let simple = functions.iter().filter(|one| is_simple(&one.body));
        let mut left: Vec<Cow<'_, Function>> = simple.map(holds::without_holds).collect();
        // A function can call another one of them, as `with_cookie` calls `add_header`.
        for _ in 0..ROUNDS {
            let count = left.len();
            left.retain(|function| {
                let Some(changed) = found.changed_parameter(&function.body, library) else {
                    return true;
                };
                let function = function.as_ref().clone();
                found
                    .functions
                    .insert(function.id, Changer { function, changed });
                false
            });
            if left.len() == count {
                break;
            }
        }
        found
    }

    /// The position of the parameter that the value of a function is a change of, if the function only
    /// calculates before.
    fn changed_parameter(&self, body: &Body, library: &Library) -> Option<usize> {
        let mut value = body.value;
        while let Expr::Block { value: inner, .. } = &body.expressions[value]
            && branches::new_record(body, value).is_none()
        {
            value = *inner;
        }
        let array = match branches::new_record(body, value) {
            Some(_) => self.changed_record(body, library, value)?,
            None => self.changed_by(body, library, value)?,
        };
        let Expr::Variable(variable) = body.expressions[array] else {
            return None;
        };
        let mut parameters = body.parameters.iter();
        let position = parameters.position(|other| *other == variable)?;
        (!body.variables[variable].is_mutable).then_some(position)
    }

    /// What a call changes, of the built-in functions or of these.
    fn changed_by(&self, body: &Body, library: &Library, call: ExprId) -> Option<ExprId> {
        if let Some(changing) = library.changing(body, call) {
            return Some(changing.array);
        }
        let Expr::Call {
            used, arguments, ..
        } = &body.expressions[call]
        else {
            return None;
        };
        let position = self.functions.get(&used.function)?.changed;
        arguments.get(position).copied()
    }

    /// The record of which `{ ..record, field: record.field.push(x) }` changes a field.
    fn changed_record(&self, body: &Body, library: &Library, value: ExprId) -> Option<ExprId> {
        let kept = kept_record(body, value);
        let mut fields = branches::new_record(body, value)?.iter();
        fields.find_map(|field| {
            let array = self.changed_by(body, library, field.value)?;
            let Expr::Field { value, name } = &body.expressions[array] else {
                return None;
            };
            let record = match (&body.expressions[*value], kept) {
                (Expr::Variable(copy), Some((variable, old))) if *copy == variable => old,
                _ => *value,
            };
            (*name == field.name).then_some(record)
        })
    }

    /// Puts the code of the functions into the steps of a body that call them. `inside` says what the
    /// body is in.
    pub(in crate::in_place) fn put_into(
        &self,
        body: &mut Body,
        library: &Library,
        inside: &Inside<'_>,
    ) {
        branches::into_branches(body, |body, variable, value| {
            self.is_change(body, library, variable, value)
        });
        chains::append_texts(body);
        chains::join(body, library);
        for _ in 0..ROUNDS {
            let mut steps = UnorderedMap::default();
            for one in self.found(body, library) {
                if let Some(new) = self.put(body, &one, inside) {
                    steps.insert(one.assign, new);
                }
            }
            if steps.is_empty() {
                break;
            }
            splice::put_before(body, &steps);
        }
        let steps = chains::apart(body, library);
        if !steps.is_empty() {
            splice::put_before(body, &steps);
        }
    }

    /// Whether an expression is a changed value of a variable, or a record with one.
    fn is_change(
        &self,
        body: &Body,
        library: &Library,
        variable: VariableId,
        value: ExprId,
    ) -> bool {
        let changes = |value: ExprId| self.is_change(body, library, variable, value);
        let expr = &body.expressions[value];
        if let Expr::Join(parts) = expr {
            let first = parts.first().map(|first| tree::root(body, *first));
            return first == Some(&Expr::Variable(variable));
        }
        if let Some(fields) = branches::new_record(body, value) {
            return fields.iter().any(|field| changes(field.value));
        }
        let is_changer =
            matches!(expr, Expr::Call { used, .. } if self.functions.get(&used.function).is_some());
        is_changer || library.changing(body, value).is_some()
    }

    /// The calls that are the new value of a variable or of a field of it, and get the old one.
    fn found(&self, body: &Body, library: &Library) -> Vec<Found> {
        let calls = |expr: &Expr| matches!(expr, Expr::Call { used, .. } if self.functions.get(&used.function).is_some());
        if !body.expressions.iter().any(|(_, expr)| calls(expr)) {
            return Vec::new();
        }
        let code = Code::new(body, library);
        let mut found = Vec::new();
        // A long function can change one variable thousands of times.
        let mut regions = UnorderedMap::default();
        for assign in code.tree.all() {
            let Expr::Assign { variable, value } = &body.expressions[*assign] else {
                continue;
            };
            let Some(call) = self.call_in(body, library, *variable, *value) else {
                continue;
            };
            if regions.get(variable).is_none() {
                regions.insert(*variable, code.region(*variable));
            }
            let region = regions.get(variable).and_then(Option::as_ref);
            let is_alone = region.is_some_and(|region| !region.may_change(*value, None));
            // An expression at two places would get steps for only one of them.
            let is_repeated = code.tree.is_repeated(*assign) || code.tree.is_repeated(call);
            if is_alone && !is_repeated {
                found.push(Found {
                    assign: *assign,
                    call,
                });
            }
        }
        found
    }

    /// The call that makes a new value of a variable, directly or as a field of a record. The steps of the
    /// function come before all of the new value, so what is written before the call has to be the same after
    /// its arguments have run. That is so for the variable, which nothing in the step changes, but not for
    /// another one: `s = z.insert({ z = z.insert(1); 2 })` begins with the old `z`.
    fn call_in(
        &self,
        body: &Body,
        library: &Library,
        variable: VariableId,
        value: ExprId,
    ) -> Option<ExprId> {
        // The first change of several, as in `items.skip_last(1).push(x)`.
        if let Some(changing) = library.changing(body, value)
            && !tree::is_read(body, changing.array)
        {
            return self.call_in(body, library, variable, changing.array);
        }
        let expr = &body.expressions[value];
        if let Expr::Call {
            used, arguments, ..
        } = expr
        {
            let position = self.functions.get(&used.function)?.changed;
            let receiver = *arguments.get(position)?;
            let is_own = tree::root(body, receiver) == &Expr::Variable(variable);
            return (used.member.is_none() && is_own).then_some(value);
        }
        let stays = |read| {
            tree::root(body, read) == &Expr::Variable(variable) || exits::is_constant(body, read)
        };
        // A change of the variable that cannot fail can run later as well.
        let can_wait = |field| {
            library.changing(body, field).is_some_and(|changing| {
                stays(changing.array) && exits::can_move(body, field, changing.owned)
            })
        };
        let fields = branches::new_record(body, value)?;
        // In `{ ..state, a: b }`, the old record is read first.
        if let Expr::Block { steps, .. } = expr
            && !steps.iter().all(|kept| stays(kept.value))
        {
            return None;
        }
        let mut fields = fields.iter().map(|field| field.value);
        fields
            .find(|field| !stays(*field) && !can_wait(*field))
            .and_then(|field| self.call_in(body, library, variable, field))
    }

    /// Puts the value of the function that `found` calls into the step, and gives the steps of its code,
    /// which come before that one.
    fn put(&self, body: &mut Body, found: &Found, inside: &Inside<'_>) -> Option<Vec<Step>> {
        let Expr::Call {
            used,
            arguments,
            effects,
        } = body.expressions[found.call].clone()
        else {
            return None;
        };
        let Changer { function, changed } = self.functions.get(&used.function)?;
        let code = inside.body_of(function, &used)?;
        let mut splice = Splice {
            code: &code,
            body,
            variables: UnorderedMap::default(),
            changed: *code.parameters.get(*changed)?,
            receiver: *arguments.get(*changed)?,
            handlers: effects.handlers,
        };
        let mut steps = Vec::new();
        for (parameter, argument) in code.parameters.iter().zip(&arguments) {
            if parameter != &splice.changed {
                let variable = splice.variable(*parameter);
                let pattern = splice
                    .body
                    .patterns
                    .alloc(Pattern::Variable(variable, None));
                steps.push(Step {
                    pattern,
                    value: *argument,
                });
            }
        }
        let mut value = code.value;
        // The old record of `{ ..record, a: b }` stays in the step, whose value it belongs to.
        while let Expr::Block {
            steps: more,
            value: inner,
        } = &code.expressions[value]
            && branches::new_record(&code, value).is_none()
        {
            for step in more {
                steps.push(splice.step(*step));
            }
            value = *inner;
        }
        let value = splice.expression(value);
        body.expressions[found.call] = body.expressions[value].clone();
        Some(steps)
    }
}

/// The variable in which a new record keeps the old one, and the old one, if it has one.
fn kept_record(body: &Body, value: ExprId) -> Option<(VariableId, ExprId)> {
    let Expr::Block { steps, .. } = &body.expressions[value] else {
        return None;
    };
    let [kept] = steps.as_ref() else {
        return None;
    };
    Some((tree::kept(body, *kept)?, kept.value))
}

/// Whether the code of a function can stand in another one.
fn is_simple(body: &Body) -> bool {
    body.places.is_of_library()
        && body.expressions.iter().count() <= MOST
        && body.expressions.iter().all(|(_, expr)| can_be_put(expr))
}

/// Whether an expression means the same in another function.
fn can_be_put(expr: &Expr) -> bool {
    !matches!(
        expr,
        // The code of a closure gets its handlers from who calls it.
        Expr::Closure { .. }
            | Expr::Return(_)
            | Expr::Loop { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Defer { .. }
            | Expr::Try { .. }
            | Expr::Perform { .. }
    )
}
