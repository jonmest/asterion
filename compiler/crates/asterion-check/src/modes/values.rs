//! Finds the places where a `local` value would be kept (MODE-04, MODE-05, MODE-20).
//!
//! A `local` value has an end: the function, closure, or block that it may not outlive. These are
//! counted from the outside, so the one with the larger number ends first.

use asterion_resolve::{
    BinaryOperator, Body, Closure, Expr, ExprId, LocalId, Mutability, Pattern, PatternId,
    Statement, TextPart,
};
use asterion_span::{NodeId, UnorderedMap};

use crate::found::Passed;
use crate::modes::resume::{Clauses, Resumable};

/// Why a value is `local`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reason {
    /// It is a parameter that is `local`.
    Parameter,
    /// It is a closure that uses a `local` value.
    Uses,
    /// It is a closure that shares a variable that can change (MODE-20).
    Shares,
}

/// How long a `local` value may be used.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limit {
    /// What it may not outlive.
    pub(super) scope: usize,
    pub(crate) reason: Reason,
    /// The variable that the reason is about.
    pub(crate) variable: LocalId,
    /// Where the value is written.
    pub(crate) node: NodeId,
    /// The parameters of clauses of `handle` that it needs, which end at `resume` (MODE-04).
    pub(super) passed: Clauses,
    /// A variable that can change, if the value is or holds a closure that shares one. Such a
    /// value in a variable that can change could be a closure that refers to itself (MODE-30).
    pub(super) shares: Option<LocalId>,
}

/// What would keep a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    Returned,
    /// It becomes a part of another value.
    Stored,
    /// It is the argument for a parameter that may keep it.
    Passed,
    /// It is the function of a task (EFF-31).
    Task,
    /// It is used where any value can be, as with `==`.
    Ordinary,
    Resumed,
    /// It is put into a variable that was declared for values that may be kept.
    Assigned(LocalId),
    /// It is put into a variable whose own `local` value can be used for longer.
    Outlived(LocalId),
    /// A closure that shares a variable is put into a variable that can change (MODE-30).
    Circle(LocalId),
    /// It is the value of a block that ends before the value may be used no more.
    Leaves,
    /// A clause of `handle` uses it after `resume`.
    AfterResume,
}

/// A `local` value that would be kept.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Problem {
    pub(crate) limit: Limit,
    pub(crate) how: Use,
}

pub(super) struct Variable {
    /// The limit of the value that it holds.
    pub(super) limit: Option<Limit>,
    /// Where it is declared.
    scope: usize,
    /// How many clauses of `handle` are around its declaration.
    pub(super) clauses: usize,
}

/// A closure that is being read.
struct Open {
    scope: usize,
    /// The limit of what it uses from outside.
    limit: Option<Limit>,
}

pub(super) struct Values<'body> {
    pub(super) body: &'body Body,
    pub(super) passed: &'body Passed,
    pub(super) variables: UnorderedMap<LocalId, Variable>,
    scope: usize,
    closures: Vec<Open>,
    /// The clauses of `handle` around the code.
    pub(super) resumable: Vec<Resumable>,
    pub(super) problems: Vec<Problem>,
    /// Whether a pattern after `|` is read, whose variables were declared by the one before.
    is_alternative: bool,
}

/// The places in the code of a declaration where a `local` value would be kept.
pub(crate) fn problems(body: &Body, passed: &Passed) -> Vec<Problem> {
    let mut values = Values {
        body,
        passed,
        variables: UnorderedMap::default(),
        scope: 0,
        closures: Vec::new(),
        resumable: Vec::new(),
        problems: Vec::new(),
        is_alternative: false,
    };
    for parameter in &body.parameters {
        let is_local = passed.parameters.contains(parameter);
        let limit = is_local.then_some(Limit {
            scope: 0,
            reason: Reason::Parameter,
            variable: *parameter,
            node: body.locals[*parameter].node,
            passed: Clauses::default(),
            shares: None,
        });
        values.declare(*parameter, limit);
    }
    values.keep(body.value, Use::Returned);
    values.problems
}

/// The limit that ends first. It needs what both need.
pub(super) fn shorter(one: Option<Limit>, other: Option<Limit>) -> Option<Limit> {
    let (Some(one), Some(other)) = (one, other) else {
        return one.or(other);
    };
    let passed = one.passed.with(other.passed);
    let shares = one.shares.or(other.shares);
    let shorter = if other.scope > one.scope { other } else { one };
    Some(Limit {
        passed,
        shares,
        ..shorter
    })
}

impl Values<'_> {
    fn declare(&mut self, local: LocalId, limit: Option<Limit>) {
        let scope = self.scope;
        // In `all @ Leaf | Wrap(all)`, the variable is as `local` as in any of the two.
        let before = self.variables.get(&local).filter(|_| self.is_alternative);
        let limit = shorter(before.and_then(|before| before.limit), limit);
        let clauses = self.resumable.len();
        let variable = Variable {
            limit,
            scope,
            clauses,
        };
        self.variables.insert(local, variable);
    }

    /// Reports the value of an expression if it is `local`.
    pub(super) fn keep(&mut self, id: ExprId, how: Use) {
        if let Some(limit) = self.value(id) {
            self.problems.push(Problem { limit, how });
        }
    }

    fn keep_all(&mut self, ids: &[ExprId], how: Use) {
        for id in ids {
            self.keep(*id, how);
        }
    }

    /// The limit of the value of an expression, if it is `local`.
    pub(super) fn value(&mut self, id: ExprId) -> Option<Limit> {
        use Expr as E;
        let node = self.body.expressions[id].node;
        match &self.body.expressions[id].content {
            E::Local(local) => self.variable(*local, node),
            E::Closure(closure) => self.closure(closure, node),
            E::Block { statements, value } => self.block(statements, *value),
            E::If { .. } | E::IfLet { .. } | E::Match { .. } | E::Handle { .. } => {
                self.branches(id)
            }
            E::For { .. } | E::While { .. } | E::WhileLet { .. } => self.repeated(id),
            E::Call { .. } | E::MethodCall { .. } | E::Template { .. } => self.call(id),
            E::Assign { place, value } => self.assign(*place, *value, node),
            E::Error(_)
            | E::Literal(_)
            | E::Function(_)
            | E::Const(_)
            | E::Constructor(_)
            | E::Operation { .. }
            | E::FunctionOf { .. }
            | E::Resume
            | E::Hole(_)
            | E::Break
            | E::Continue => None,
            E::Text(_)
            | E::Display(_)
            | E::Embedded(_)
            | E::Tuple(_)
            | E::List { .. }
            | E::Record { .. }
            | E::Update { .. }
            | E::Try(_) => self.built(id),
            E::Return(_)
            | E::Binary { .. }
            | E::Unary { .. }
            | E::Field { .. }
            | E::Element { .. }
            | E::Index { .. }
            | E::Question(_) => self.read(id),
        }
    }

    /// A new value that is built from others, which become parts of it. It is never `local`.
    fn built(&mut self, id: ExprId) -> Option<Limit> {
        let content = &self.body.expressions[id].content;
        if let Expr::Text(parts) = content {
            for part in parts {
                if let TextPart::Value(value) = part {
                    self.value(*value);
                }
            }
        }
        if let Expr::Display(value) = content {
            // The text is a new value, which cannot hold the one that it shows.
            self.value(*value);
        }
        if let Expr::Embedded(value) = content {
            // The function `embed` can take a `local` value. Without one, the value itself goes
            // into the array.
            if self.passed.stored.contains(value) {
                self.keep(*value, Use::Stored);
            } else if self.passed.kept.contains(value) {
                self.keep(*value, Use::Passed);
            } else {
                self.value(*value);
            }
        }
        if let Expr::Tuple(parts) = content {
            self.keep_all(parts, Use::Stored);
        }
        if let Expr::List { elements, rest } = content {
            self.keep_all(elements, Use::Stored);
            self.keep_all(rest.as_slice(), Use::Stored);
        }
        if let Expr::Record { fields, .. } = content {
            for field in fields {
                self.keep(field.value, Use::Stored);
            }
        }
        if let Expr::Update { base, fields, .. } = content {
            // The parts of a `local` value are ordinary values (MODE-06).
            let copied = self.value(*base);
            let before = self.resumed();
            for field in fields {
                self.keep(field.value, Use::Stored);
            }
            // The other fields are read after the new ones are known.
            self.check_resumed_since(copied, &before);
        }
        if let Expr::Try(value) = content {
            // The value becomes a part of a `Result`.
            self.keep(*value, Use::Stored);
        }
        None
    }

    /// Code that reads values. What is read out of a `local` value is ordinary (MODE-06).
    fn read(&mut self, id: ExprId) -> Option<Limit> {
        let content = &self.body.expressions[id].content;
        if let Expr::Return(value) = content {
            self.keep_all(value.as_slice(), Use::Returned);
        }
        if let Expr::Binary {
            operator,
            left,
            right,
        } = content
        {
            // A range holds both of its ends.
            let is_range = matches!(
                operator,
                BinaryOperator::Range | BinaryOperator::RangeInclusive
            );
            if is_range || self.passed.gives_back.contains(&id) {
                self.keep_all(&[*left, *right], Use::Ordinary);
            } else {
                self.value(*left);
                self.value(*right);
            }
        }
        if let Expr::Unary { operand, .. } = content {
            if self.passed.gives_back.contains(&id) {
                self.keep(*operand, Use::Ordinary);
            } else {
                self.value(*operand);
            }
        }
        if let Expr::Field { value, .. } | Expr::Element { value, .. } | Expr::Question(value) =
            content
        {
            self.value(*value);
        }
        if let Expr::Index { value, position } = content {
            let indexed = self.value(*value);
            let before = self.resumed();
            self.keep(*position, Use::Ordinary);
            // The value is read after the position is known.
            self.check_resumed_since(indexed, &before);
        }
        None
    }

    /// A variable that is used. Closures around it that it does not belong to get its limit, and
    /// they share it if it can change (MODE-20).
    pub(super) fn variable(&mut self, local: LocalId, node: NodeId) -> Option<Limit> {
        let held = self.used(local, node);
        if let Some(held) = held {
            self.check_resumed(held);
        }
        held
    }

    /// A variable that is read or assigned.
    pub(super) fn used(&mut self, local: LocalId, node: NodeId) -> Option<Limit> {
        let variable = self.variables.get(&local)?;
        let held = variable.limit.map(|limit| Limit { node, ..limit });
        let scope = variable.scope;
        let can_change = self.body.locals[local].mutability == Mutability::Mutable;
        let shared = can_change.then_some(Limit {
            scope,
            reason: Reason::Shares,
            variable: local,
            node,
            passed: Clauses::default(),
            shares: Some(local),
        });
        let used = held.map(|limit| Limit {
            reason: match limit.reason {
                Reason::Parameter | Reason::Uses => Reason::Uses,
                Reason::Shares => Reason::Shares,
            },
            ..limit
        });
        for closure in &mut self.closures {
            for limit in [used, shared].into_iter().flatten() {
                if limit.scope < closure.scope {
                    closure.limit = shorter(closure.limit, Some(limit));
                }
            }
        }
        held
    }

    fn closure(&mut self, closure: &Closure, node: NodeId) -> Option<Limit> {
        self.scope += 1;
        let scope = self.scope;
        self.closures.push(Open { scope, limit: None });
        for parameter in &closure.parameters {
            self.parameter(parameter.pattern);
        }
        // The result of a call is an ordinary value (MODE-06).
        self.keep(closure.value, Use::Returned);
        self.scope -= 1;
        let open = self.closures.pop()?;
        open.limit.map(|limit| Limit { node, ..limit })
    }

    /// Declares the parameter of a closure.
    fn parameter(&mut self, pattern: PatternId) {
        self.parameter_of(pattern, Clauses::default());
    }

    /// Declares the parameter of a closure, or of a clause of `handle`. A `local` one of a clause
    /// ends at `resume`, which `ends` says.
    pub(super) fn parameter_of(&mut self, pattern: PatternId, ends: Clauses) {
        let is_local = self.passed.local.contains(&pattern);
        let limit = self.whole(pattern).filter(|_| is_local);
        let limit = limit.map(|variable| Limit {
            scope: self.scope,
            reason: Reason::Parameter,
            variable,
            node: self.body.locals[variable].node,
            passed: ends.of(variable),
            shares: None,
        });
        self.bind(pattern, limit);
    }

    /// A variable that a pattern uses for the whole value, as `all` in `all @ Some(_)`.
    fn whole(&self, pattern: PatternId) -> Option<LocalId> {
        match &self.body.patterns[pattern].content {
            Pattern::Variable(variable, _) => Some(*variable),
            // All alternatives have the same variables (EXP-13), but not at the same places.
            Pattern::Or(parts) => parts.iter().find_map(|part| self.whole(*part)),
            Pattern::Constructor { .. }
            | Pattern::Record { .. }
            | Pattern::Tuple(_)
            | Pattern::List { .. }
            | Pattern::Error(_)
            | Pattern::Wildcard
            | Pattern::Literal(..) => None,
        }
    }

    /// Declares the variables of a pattern. Only a variable for the whole value can be `local`,
    /// because nothing contains a `local` value (MODE-06).
    pub(super) fn bind(&mut self, pattern: PatternId, limit: Option<Limit>) {
        match &self.body.patterns[pattern].content {
            Pattern::Variable(variable, inner) => {
                self.declare(*variable, limit);
                // `all @ other` gives the whole value to both.
                if let Some(inner) = inner {
                    self.bind(*inner, limit);
                }
            }
            Pattern::Or(parts) => {
                let was_alternative = self.is_alternative;
                for part in parts {
                    self.bind(*part, limit);
                    self.is_alternative = true;
                }
                self.is_alternative = was_alternative;
            }
            Pattern::Constructor { payload, .. } => {
                for part in payload.iter().flatten() {
                    self.bind(*part, None);
                }
            }
            Pattern::Record { fields, .. } => {
                for field in fields {
                    self.bind(field.pattern, None);
                }
            }
            Pattern::Tuple(parts) => {
                for part in parts {
                    self.bind(*part, None);
                }
            }
            Pattern::List { elements, rest } => {
                for part in elements.iter().chain(rest) {
                    self.bind(*part, None);
                }
            }
            Pattern::Error(_) | Pattern::Wildcard | Pattern::Literal(..) => {}
        }
    }

    /// The scope of the code that is being read.
    pub(super) fn scope(&self) -> usize {
        self.scope
    }

    /// Something with its own end. A value that may not outlive it cannot be its value (MODE-04).
    pub(super) fn scoped(
        &mut self,
        inside: impl FnOnce(&mut Self) -> Option<Limit>,
    ) -> Option<Limit> {
        self.scope += 1;
        let limit = inside(self);
        let leaves = limit.filter(|limit| limit.scope >= self.scope);
        self.scope -= 1;
        if let Some(limit) = leaves {
            let how = Use::Leaves;
            self.problems.push(Problem { limit, how });
            return None;
        }
        limit
    }

    fn block(&mut self, statements: &[Statement], value: Option<ExprId>) -> Option<Limit> {
        self.scoped(|values| {
            let mut deferred = Vec::new();
            for statement in statements {
                match *statement {
                    Statement::Let { pattern, value, .. } => {
                        let limit = values.value(value);
                        values.bind(pattern, limit);
                    }
                    Statement::Defer(value) => deferred.push(value),
                    Statement::Expression(value) => {
                        values.value(value);
                    }
                }
            }
            let limit = value.and_then(|value| values.value(value));
            // What is deferred runs when the block ends, the last one first (EXP-33).
            for value in deferred.into_iter().rev() {
                values.value(value);
            }
            limit
        })
    }
}
