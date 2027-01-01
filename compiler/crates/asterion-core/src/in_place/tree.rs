//! How the expressions of a body are nested.

use asterion_span::{UnorderedMap, UnorderedSet};

use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, Handler, PatternId, Return, Step, VariableId};

/// The expressions that a body runs, and the one around each. The arena of a body can also hold
/// expressions that nothing refers to, which never run.
pub(super) struct Tree {
    /// Every expression that runs, in the order of the arena, except the body itself.
    parents: UnorderedMap<ExprId, Link>,
    /// The expressions that more than one other refers to.
    repeated: UnorderedSet<ExprId>,
    /// The expressions that run, in the order of the arena.
    all: Vec<ExprId>,
}

impl Tree {
    pub(super) fn of(body: &Body) -> Self {
        let mut tree = Self {
            parents: UnorderedMap::default(),
            repeated: UnorderedSet::default(),
            all: Vec::new(),
        };
        let mut found = UnorderedSet::default();
        found.insert(body.value);
        let mut left = vec![body.value];
        while let Some(expr) = left.pop() {
            for child in children(&body.expressions[expr]) {
                let link = Link {
                    expr,
                    reach: child.reach,
                };
                if tree.parents.insert(child.expr, link).is_some() || !found.insert(child.expr) {
                    tree.repeated.insert(child.expr);
                    continue;
                }
                left.push(child.expr);
            }
        }
        let runs = body.expressions.iter().map(|(id, _)| id);
        tree.all = runs.filter(|id| found.contains(id)).collect();
        tree
    }

    /// The expressions that run, in the order of the arena.
    pub(super) fn all(&self) -> &[ExprId] {
        &self.all
    }

    /// The link to the expression around one.
    pub(super) fn link(&self, expr: ExprId) -> Option<Link> {
        self.parents.get(&expr).copied()
    }

    /// The expression around one.
    pub(super) fn parent(&self, expr: ExprId) -> Option<ExprId> {
        self.link(expr).map(|link| link.expr)
    }

    /// Whether more than one expression refers to this one, so that it has no single place.
    pub(super) fn is_repeated(&self, expr: ExprId) -> bool {
        self.repeated.contains(&expr)
    }

    /// The expressions that run and read a variable, in the order of the arena.
    pub(super) fn reads(&self, body: &Body, variable: VariableId) -> Vec<ExprId> {
        let reads = self.all.iter().copied();
        let reads = reads.filter(|id| body.expressions[*id] == Expr::Variable(variable));
        reads.collect()
    }
}

/// Whether code runs where it is written, or maybe later, from somewhere else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// Where it is written, such as an argument.
    Here,
    /// Later, such as the body of a closure.
    Later,
}

/// An expression inside of another, or the one around it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Link {
    pub(crate) expr: ExprId,
    pub(crate) reach: Reach,
}

/// The variables that the patterns of steps declare.
pub(super) fn declared(body: &Body, steps: &[Step]) -> Vec<VariableId> {
    variables_in(body, steps.iter().map(|step| step.pattern).collect())
}

/// The variables that an expression declares, for the code in it or after it.
pub(crate) fn declared_by(body: &Body, id: ExprId) -> Vec<VariableId> {
    match &body.expressions[id] {
        Expr::Block { steps, .. } => declared(body, steps),
        Expr::Match { arms, .. } => {
            variables_in(body, arms.iter().map(|arm| arm.pattern).collect())
        }
        Expr::Closure { parameters, .. } => parameters.to_vec(),
        Expr::Try { handler, .. } => vec![*handler],
        Expr::Handle {
            handlers,
            on_return,
            ..
        } => {
            let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
            let parameters = clauses.flat_map(|clause| clause.parameters.iter().copied());
            let handlers = handlers.iter().map(|handler| handler.variable);
            let finish = on_return.iter().map(|finish| finish.parameter);
            handlers.chain(parameters).chain(finish).collect()
        }
        Expr::Literal(_)
        | Expr::Variable(_)
        | Expr::Call { .. }
        | Expr::Apply { .. }
        | Expr::Function(_)
        | Expr::Value(_)
        | Expr::Tuple(_)
        | Expr::Create { .. }
        | Expr::Array { .. }
        | Expr::List { .. }
        | Expr::Wrap { .. }
        | Expr::Element { .. }
        | Expr::Field { .. }
        | Expr::Arithmetic { .. }
        | Expr::Negate { .. }
        | Expr::Compare { .. }
        | Expr::Not(_)
        | Expr::Text { .. }
        | Expr::BuiltIn { .. }
        | Expr::Join(_)
        | Expr::Perform { .. }
        | Expr::Resume(_)
        | Expr::Defer { .. }
        | Expr::Assign { .. }
        | Expr::Loop { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::Return(_)
        | Expr::Panic(_) => Vec::new(),
    }
}

/// The variable that a step gives its whole value to, and that never gets another one.
pub(super) fn kept(body: &Body, step: Step) -> Option<VariableId> {
    let Pattern::Variable(variable, None) = body.patterns[step.pattern] else {
        return None;
    };
    (!body.variables[variable].is_mutable).then_some(variable)
}

/// The variables of some patterns.
fn variables_in(body: &Body, mut left: Vec<PatternId>) -> Vec<VariableId> {
    let mut found = Vec::new();
    while let Some(pattern) = left.pop() {
        match &body.patterns[pattern] {
            Pattern::Any | Pattern::Literal(_) => {}
            Pattern::Variable(variable, inner) => {
                found.push(*variable);
                left.extend(inner);
            }
            Pattern::Tuple(parts) | Pattern::Or(parts) => left.extend(parts.iter()),
            Pattern::Array { elements, rest, .. } => {
                left.extend(elements.iter());
                left.extend(rest);
            }
            Pattern::Fields { fields, .. } => left.extend(fields.iter().map(|field| field.pattern)),
            Pattern::Wrapped(inner) => left.push(*inner),
        }
    }
    found
}

/// Links to code that runs where it is written.
fn here(ids: impl IntoIterator<Item = ExprId>) -> Vec<Link> {
    let links = ids.into_iter().map(|expr| Link {
        expr,
        reach: Reach::Here,
    });
    links.collect()
}

/// The expressions directly inside of one.
pub(crate) fn children(expr: &Expr) -> Vec<Link> {
    match expr {
        Expr::Literal(_)
        | Expr::Variable(_)
        | Expr::Function(_)
        | Expr::Value(_)
        | Expr::Break(_)
        | Expr::Continue(_) => Vec::new(),
        Expr::Block { steps, value } => here(steps.iter().map(|step| step.value).chain([*value])),
        Expr::Match { value, arms } => {
            let arms = arms
                .iter()
                .flat_map(|arm| arm.condition.into_iter().chain([arm.value]));
            here([*value].into_iter().chain(arms))
        }
        Expr::Call { arguments, .. }
        | Expr::BuiltIn { arguments, .. }
        | Expr::Perform { arguments, .. }
        | Expr::Tuple(arguments)
        | Expr::Array {
            elements: arguments,
            ..
        }
        | Expr::Join(arguments) => here(arguments.iter().copied()),
        Expr::Apply {
            function,
            arguments,
            ..
        } => here([*function].into_iter().chain(arguments.iter().copied())),
        Expr::Create { fields, .. } => here(fields.iter().map(|field| field.value)),
        Expr::List { elements, rest, .. } => here(elements.iter().copied().chain(*rest)),
        Expr::Wrap { value, .. }
        | Expr::Element { value, .. }
        | Expr::Field { value, .. }
        | Expr::Negate { operand: value, .. }
        | Expr::Not(value)
        | Expr::Text { value, .. }
        | Expr::Resume(value)
        | Expr::Try { value, .. }
        | Expr::Assign { value, .. }
        | Expr::Loop { body: value, .. }
        | Expr::Return(value)
        | Expr::Panic(value) => here([*value]),
        Expr::Arithmetic { left, right, .. } | Expr::Compare { left, right, .. } => {
            here([*left, *right])
        }
        Expr::Closure { value, .. } | Expr::Defer { value, .. } => vec![later(*value)],
        Expr::Handle {
            handlers,
            value,
            on_return,
            result: _,
        } => handled(handlers, *value, on_return.as_ref()),
    }
}

/// The same expressions, in the order in which they run, for whoever changes them.
pub(crate) fn children_mut(expr: &mut Expr) -> Vec<&mut ExprId> {
    match expr {
        Expr::Literal(_)
        | Expr::Variable(_)
        | Expr::Function(_)
        | Expr::Value(_)
        | Expr::Break(_)
        | Expr::Continue(_) => Vec::new(),
        Expr::Block { steps, value } => {
            let steps = steps.iter_mut().map(|step| &mut step.value);
            steps.chain([value]).collect()
        }
        Expr::Match { value, arms } => {
            let arms = arms.iter_mut();
            let arms = arms.flat_map(|arm| arm.condition.iter_mut().chain([&mut arm.value]));
            [value].into_iter().chain(arms).collect()
        }
        Expr::Call { arguments, .. }
        | Expr::BuiltIn { arguments, .. }
        | Expr::Perform { arguments, .. }
        | Expr::Tuple(arguments)
        | Expr::Array {
            elements: arguments,
            ..
        }
        | Expr::Join(arguments) => arguments.iter_mut().collect(),
        Expr::Apply {
            function,
            arguments,
            ..
        } => [function].into_iter().chain(arguments.iter_mut()).collect(),
        Expr::Create { fields, .. } => fields.iter_mut().map(|field| &mut field.value).collect(),
        Expr::List { elements, rest, .. } => elements.iter_mut().chain(rest).collect(),
        Expr::Wrap { value, .. }
        | Expr::Element { value, .. }
        | Expr::Field { value, .. }
        | Expr::Negate { operand: value, .. }
        | Expr::Not(value)
        | Expr::Text { value, .. }
        | Expr::Resume(value)
        | Expr::Try { value, .. }
        | Expr::Assign { value, .. }
        | Expr::Loop { body: value, .. }
        | Expr::Return(value)
        | Expr::Panic(value)
        | Expr::Closure { value, .. }
        | Expr::Defer { value, .. } => vec![value],
        Expr::Arithmetic { left, right, .. } | Expr::Compare { left, right, .. } => {
            vec![left, right]
        }
        Expr::Handle {
            handlers,
            value,
            on_return,
            result: _,
        } => handled_mut(handlers, value, on_return.as_mut()),
    }
}

/// The same as `handled`.
fn handled_mut<'body>(
    handlers: &'body mut [Handler],
    value: &'body mut ExprId,
    on_return: Option<&'body mut Return>,
) -> Vec<&'body mut ExprId> {
    let clauses = handlers.iter_mut();
    let clauses = clauses.flat_map(|handler| &mut handler.clauses);
    let clauses = clauses.map(|clause| &mut clause.value);
    let finish = on_return.map(|finish| &mut finish.value);
    [value].into_iter().chain(clauses).chain(finish).collect()
}

/// The code that a handler handles runs where it is written, and its clauses later.
fn handled(handlers: &[Handler], value: ExprId, on_return: Option<&Return>) -> Vec<Link> {
    let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
    let clauses = clauses.map(|clause| later(clause.value));
    let finish = on_return.map(|finish| later(finish.value));
    here([value])
        .into_iter()
        .chain(clauses)
        .chain(finish)
        .collect()
}

/// A link to code that may run later, from somewhere else.
fn later(expr: ExprId) -> Link {
    Link {
        expr,
        reach: Reach::Later,
    }
}

/// What an expression reads a field of, or the expression itself if it reads none.
pub(super) fn root(body: &Body, mut expr: ExprId) -> &Expr {
    while let Expr::Field { value, .. } = &body.expressions[expr] {
        expr = *value;
    }
    &body.expressions[expr]
}

/// Whether an expression only reads a variable, or a field of one.
pub(super) fn is_read(body: &Body, expr: ExprId) -> bool {
    matches!(root(body, expr), Expr::Variable(_) | Expr::Literal(_))
}
