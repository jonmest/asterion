//! Puts the code of functions of the library that change what they get into the step that calls them
//! (TYP-91, decision 0079).
//!
//! `map = map.insert(key, value)` calls a function that first finds the place of the key and then puts the
//! value there. A function cannot change what it gets in place, because it does not know who else has it.
//! With its code in the step, the change is made to the variable itself, and the rest of this pass sees it
//! as it sees `items = array_push(items, x)`: the step becomes `let place = map_find(map, key, compare)`,
//! and then `map = map_put(map, place, key, value)`.
//!
//! This is done for functions of the library whose value is such a change of a parameter, after steps that
//! only calculate, and only where nothing between the read of the variable and the change can change it.

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::copies::{self, Inside};
use crate::in_place::library::Library;
use crate::in_place::tree;
use crate::in_place::variables::Code;
use crate::in_place::{branches, chains, exits};
use crate::pattern::Pattern;
use crate::tree::{Body, Effects, Expr, ExprId, Function, PatternId, Step, VariableId};
use crate::ty::Ty;

/// How often the pass looks for more calls: another field of the same record can have one, and a function
/// that was put in can call another one.
const ROUNDS: usize = 8;

/// The functions of the library that change a parameter.
pub(super) struct Changers {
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
    pub(super) fn new(functions: &[Function], library: &Library) -> Self {
        let mut found = Self {
            functions: UnorderedMap::default(),
        };
        for function in functions {
            if function.body.places.is_of_library()
                && let Some(changed) = changed_parameter(&function.body, library)
            {
                let function = function.clone();
                found
                    .functions
                    .insert(function.id, Changer { function, changed });
            }
        }
        found
    }

    /// Puts the code of the functions into the steps of a body that call them. `inside` says what the
    /// body is in.
    pub(super) fn put_into(&self, body: &mut Body, library: &Library, inside: &Inside<'_>) {
        branches::into_branches(body, |body, variable, value| {
            self.is_change(body, library, variable, value)
        });
        append_texts(body);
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
            put_before(body, &steps);
        }
        let steps = chains::apart(body, library);
        if !steps.is_empty() {
            put_before(body, &steps);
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
            let first = parts.first().map(|first| root(body, *first));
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
        for assign in code.tree.all() {
            let Expr::Assign { variable, value } = &body.expressions[*assign] else {
                continue;
            };
            let Some(call) = self.call_in(body, library, *value) else {
                continue;
            };
            let is_alone = code
                .region(*variable)
                .is_some_and(|region| !region.may_change(*value, None));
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

    /// The call that makes a new value, directly or as a field of a record. What the record has before it
    /// is calculated after the steps of the function then, so it can only be read there.
    fn call_in(&self, body: &Body, library: &Library, value: ExprId) -> Option<ExprId> {
        // The first change of several, as in `items.skip_last(1).push(x)`.
        if let Some(changing) = library.changing(body, value)
            && !is_read(body, changing.array)
        {
            return self.call_in(body, library, changing.array);
        }
        let expr = &body.expressions[value];
        if let Expr::Call {
            used, arguments, ..
        } = expr
        {
            let position = self.functions.get(&used.function)?.changed;
            let receiver = *arguments.get(position)?;
            return (used.member.is_none() && is_read(body, receiver)).then_some(value);
        }
        // The steps of the function come before the whole record, and so before the fields that are written
        // before the call. Nobody can tell if those only read or change something that cannot fail.
        let fields = branches::new_record(body, value)?;
        let mut fields = fields.iter().map(|field| field.value);
        fields
            .find(|field| !is_read(body, *field) && !is_ready(body, library, *field))
            .and_then(|field| self.call_in(body, library, field))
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
        while let Expr::Block {
            steps: more,
            value: inner,
        } = &code.expressions[value]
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

/// Writes a new value of a variable, or of a field of it, that is its old text with something after it as
/// [`CollectionOperation::TextAppend`], which this pass knows (TYP-92).
fn append_texts(body: &mut Body) {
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
    if root(body, first) != &Expr::Variable(variable) || parts < 2 {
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

/// What an expression reads a field of, or the expression itself if it reads none.
fn root(body: &Body, mut expr: ExprId) -> &Expr {
    while let Expr::Field { value, .. } = &body.expressions[expr] {
        expr = *value;
    }
    &body.expressions[expr]
}

/// Whether an expression only reads a variable, or a field of one.
pub(super) fn is_read(body: &Body, expr: ExprId) -> bool {
    matches!(root(body, expr), Expr::Variable(_) | Expr::Literal(_))
}

/// Whether an expression only changes something that is read, in a way that cannot fail.
fn is_ready(body: &Body, library: &Library, expr: ExprId) -> bool {
    library.changing(body, expr).is_some_and(|changing| {
        is_read(body, changing.array) && exits::can_move(body, expr, changing.owned)
    })
}

/// The position of the parameter that the value of a function is a change of, if the function only
/// calculates before.
fn changed_parameter(body: &Body, library: &Library) -> Option<usize> {
    let mut value = body.value;
    while let Expr::Block { value: inner, .. } = &body.expressions[value] {
        value = *inner;
    }
    let array = library.changing(body, value)?.array;
    let Expr::Variable(variable) = body.expressions[array] else {
        return None;
    };
    let position = body
        .parameters
        .iter()
        .position(|other| *other == variable)?;
    let is_simple = body.expressions.iter().all(|(_, expr)| can_be_put(expr));
    (is_simple && !body.variables[variable].is_mutable).then_some(position)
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

/// Puts steps before the expressions that they are for: into the block that has the expression as a step,
/// or into a new one around it.
fn put_before(body: &mut Body, new: &UnorderedMap<ExprId, Vec<Step>>) {
    for id in runs_with(body, new) {
        let children = tree::children(&body.expressions[id]);
        if !children.iter().any(|child| new.get(&child.expr).is_some()) {
            continue;
        }
        let mut expr = body.expressions[id].clone();
        if let Expr::Block { steps, value } = &mut expr {
            *steps = with_steps_before(steps, *value, new);
        } else {
            for child in copies::children_mut(&mut expr) {
                *child = around(body, new, *child);
            }
        }
        body.expressions[id] = expr;
    }
    body.value = around(body, new, body.value);
}

/// The expressions that run when these steps are in the body. A step can have another expression inside
/// of it that gets some.
fn runs_with(body: &Body, new: &UnorderedMap<ExprId, Vec<Step>>) -> Vec<ExprId> {
    let mut seen = UnorderedSet::default();
    let mut found = Vec::new();
    let mut left = vec![body.value];
    while let Some(id) = left.pop() {
        if seen.insert(id) {
            found.push(id);
            let children = tree::children(&body.expressions[id]);
            left.extend(children.iter().map(|child| child.expr));
            left.extend(new.get(&id).into_iter().flatten().map(|step| step.value));
        }
    }
    found
}

/// The steps of a block, with the new ones before each that has some, and before its value.
fn with_steps_before(
    steps: &[Step],
    value: ExprId,
    new: &UnorderedMap<ExprId, Vec<Step>>,
) -> Box<[Step]> {
    let mut longer = Vec::new();
    for step in steps {
        longer.extend(new.get(&step.value).into_iter().flatten());
        longer.push(*step);
    }
    longer.extend(new.get(&value).into_iter().flatten());
    longer.into()
}

/// A block with the steps for an expression around it, or the expression itself if it has none.
fn around(body: &mut Body, new: &UnorderedMap<ExprId, Vec<Step>>, expr: ExprId) -> ExprId {
    let Some(steps) = new.get(&expr) else {
        return expr;
    };
    body.expressions.alloc(Expr::Block {
        steps: steps.as_slice().into(),
        value: expr,
    })
}

/// Copies code into a body.
struct Splice<'code> {
    code: &'code Body,
    body: &'code mut Body,
    /// The variables of the code in the body.
    variables: UnorderedMap<VariableId, VariableId>,
    /// The parameter that is changed.
    changed: VariableId,
    /// What it is in the body: a variable, or a field of one.
    receiver: ExprId,
    /// Who handles the effects of the call. The code of the function finds them as what its caller
    /// provides, and in the body they have to be named.
    handlers: Box<[VariableId]>,
}

impl Splice<'_> {
    fn variable(&mut self, variable: VariableId) -> VariableId {
        if let Some(known) = self.variables.get(&variable) {
            return *known;
        }
        let new = self
            .body
            .variables
            .alloc(self.code.variables[variable].clone());
        self.variables.insert(variable, new);
        new
    }

    fn step(&mut self, step: Step) -> Step {
        Step {
            value: self.expression(step.value),
            pattern: self.pattern(step.pattern),
        }
    }

    fn expression(&mut self, id: ExprId) -> ExprId {
        let mut expr = self.code.expressions[id].clone();
        if expr == Expr::Variable(self.changed) {
            return self.read(self.receiver);
        }
        for child in copies::children_mut(&mut expr) {
            *child = self.expression(*child);
        }
        if let Expr::Variable(variable) | Expr::Assign { variable, .. } = &mut expr {
            *variable = self.variable(*variable);
        }
        if let Expr::Call { effects, .. }
        | Expr::Apply { effects, .. }
        | Expr::BuiltIn { effects, .. } = &mut expr
            && effects.row != Ty::pure()
        {
            let own = effects.handlers.iter();
            effects.handlers = own.chain(&self.handlers).copied().collect();
        }
        if let Expr::Block { steps, .. } = &mut expr {
            for step in steps {
                step.pattern = self.pattern(step.pattern);
            }
        }
        if let Expr::Match { arms, .. } = &mut expr {
            for arm in arms {
                arm.pattern = self.pattern(arm.pattern);
            }
        }
        self.body.expressions.alloc(expr)
    }

    /// Another read of the same variable or field, because each has a place of its own.
    fn read(&mut self, id: ExprId) -> ExprId {
        let mut expr = self.body.expressions[id].clone();
        if let Expr::Field { value, .. } = &mut expr {
            *value = self.read(*value);
        }
        self.body.expressions.alloc(expr)
    }

    fn pattern(&mut self, id: PatternId) -> PatternId {
        let mut pattern = self.code.patterns[id].clone();
        match &mut pattern {
            Pattern::Any | Pattern::Literal(_) => {}
            Pattern::Variable(variable, inner) => {
                *variable = self.variable(*variable);
                if let Some(inner) = inner {
                    *inner = self.pattern(*inner);
                }
            }
            Pattern::Tuple(parts)
            | Pattern::Or(parts)
            | Pattern::Array {
                elements: parts, ..
            } => {
                for part in parts {
                    *part = self.pattern(*part);
                }
            }
            Pattern::Fields { fields, .. } => {
                for field in fields {
                    field.pattern = self.pattern(field.pattern);
                }
            }
            Pattern::Wrapped(inner) => *inner = self.pattern(*inner),
        }
        self.body.patterns.alloc(pattern)
    }
}
