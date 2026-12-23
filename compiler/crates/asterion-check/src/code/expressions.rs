//! The types of expressions.
//!
//! What is known about the type of an expression is passed down into it, so that closures and
//! variants can use it, and mistakes are reported where they are (TYP-15).

use asterion_diag::{Edge, Edit, Fix, Report};
use asterion_resolve::{Arm, Expr, ExprId, LocalId, PatternId, Primitive, Sign, Statement};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::{Checker, Hole};
use crate::code::effects::resume::Impossible;
use crate::code::effects::scopes::Limit;
use crate::code::literals::generic::Written;
use crate::code::methods::MethodCall;
use crate::found::TypeAt;
use crate::matches::coverage::{Candidate, Choice, ChoiceKind};
use crate::matches::usefulness::Counts;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Origin, VariableKind};

/// A pattern, and the type of the value that it is compared with.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fit {
    pub(crate) pattern: PatternId,
    pub(crate) ty: TyId,
}

/// The block of an `if` that is used if its condition is true.
struct Branch {
    /// For `if let`.
    fit: Option<Fit>,
    block: ExprId,
}

#[derive(Clone, Copy)]
struct If {
    condition: ExprId,
    then: ExprId,
    otherwise: Option<ExprId>,
}

impl If {
    fn new(condition: ExprId, then: ExprId, otherwise: Option<ExprId>) -> Self {
        Self {
            condition,
            then,
            otherwise,
        }
    }
}

#[derive(Clone, Copy)]
struct IfLet {
    pattern: PatternId,
    value: ExprId,
    then: ExprId,
    otherwise: Option<ExprId>,
}

impl IfLet {
    fn new(pattern: PatternId, value: ExprId, then: ExprId, otherwise: Option<ExprId>) -> Self {
        Self {
            pattern,
            value,
            then,
            otherwise,
        }
    }
}

impl Checker<'_, '_> {
    /// Finds the type of an expression. If it should be `want`, the result is that type, and other
    /// types are reported.
    pub(crate) fn expr(&mut self, id: ExprId, want: Option<Want>) -> TyId {
        if let Some(want) = want
            && matches!(want.because, Because::Statement)
            && !self.passes_on(id)
        {
            let ty = self.expr(id, None);
            self.check_not_ignored(id, ty);
            return want.ty;
        }
        let node = self.node(id);
        if let Some(want) = want {
            self.note_hidden(id, want);
        }
        let found = self.infer(id, node, want);
        self.record_expr(id, found);
        if let Some(want) = want
            && (self.is_task_at_the_end(id, found, want) || self.is_forgotten(id, found, want))
        {
            return want.ty;
        }
        match want {
            Some(want) if !self.passes_on(id) => {
                if let Ty::Function(_) = self.unifier.get(found) {
                    self.found.wanted.push(TypeAt { id, ty: want.ty });
                }
                self.expect(found, want, node)
            }
            Some(want) => want.ty,
            None => found,
        }
    }

    /// Whether the parts of an expression have already been checked against the type that is wanted.
    fn passes_on(&self, id: ExprId) -> bool {
        matches!(
            self.body.expressions[id].content,
            Expr::Block { .. } | Expr::If { .. } | Expr::IfLet { .. } | Expr::Match { .. }
        )
    }

    pub(crate) fn infer(&mut self, id: ExprId, n: NodeId, want: Option<Want>) -> TyId {
        use Expr as E;
        match &self.body.expressions[id].content {
            E::Error(error) => self.poison(*error),
            E::Literal(literal) => self.literal(*literal, Sign::Plus, n, Written::Here(id)),
            E::Local(local) => self.local(*local, n),
            E::Function(_)
            | E::Const(_)
            | E::Constructor(_)
            | E::Operation { .. }
            | E::FunctionOf { .. } => self.name(id, n, want),
            E::Question(_) | E::Resume | E::Handle { .. } => self.with_effects(id, want),
            E::Hole(name) => self.hole(*name, n, want),
            E::Tuple(elements) => self.tuple(elements, want),
            E::List { elements, rest } => self.list(elements, *rest, n, want),
            E::Record {
                constructor,
                fields,
            } => self.record(id, *constructor, fields, want),
            E::Update { base, fields } => self.update(*base, fields),
            E::Field { value, name } => self.field(*value, *name, n),
            E::Element { value, position } => self.element(*value, *position, n),
            E::Block { statements, value } => self.block(statements, *value, n, want),
            E::If { .. } | E::IfLet { .. } => self.any_if(id, n, want),
            E::Match { value, arms } => self.match_(*value, arms, n, want),
            E::Closure(closure) => self.closure(id, closure, want),
            E::For { .. }
            | E::While { .. }
            | E::WhileLet { .. }
            | E::Break
            | E::Continue
            | E::Return(_)
            | E::Assign { .. } => self.control(id, n),
            E::Binary {
                operator,
                left,
                right,
            } => self.binary(id, *operator, *left, *right),
            E::Unary { operator, operand } => self.unary(id, *operator, *operand),
            E::Call {
                function,
                arguments,
            } => self.call(id, *function, arguments, want),
            E::MethodCall {
                receiver,
                name,
                arguments,
            } => self.method_call(MethodCall::new(id, *receiver, *name, arguments), want),
            E::Text(_) | E::Display(_) => self.text_with_values(id),
            E::Index { value, position } => self.index(*value, *position, n),
            E::Current(place) => self.current(*place, n),
            E::Embedded(value) => self.embedded(id, *value, want),
            E::Template {
                function,
                arguments,
            } => self.template(id, *function, arguments, want),
        }
    }

    fn local(&mut self, local: LocalId, node: NodeId) -> TyId {
        match self.found.locals.get(&local) {
            Some(ty) => *ty,
            None => self.lost_variable(node),
        }
    }

    /// The value that the place of an assignment has before it. The type of the place is known,
    /// because it is found first.
    // [EXP-54]
    fn current(&mut self, place: ExprId, node: NodeId) -> TyId {
        match self.found.type_of(place) {
            Some(ty) => ty,
            None => self.fail_broken(node, "the place of an assignment has no type"),
        }
    }

    fn any_if(&mut self, id: ExprId, node: NodeId, want: Option<Want>) -> TyId {
        let content = &self.body.expressions[id].content;
        if let Expr::If {
            condition,
            then,
            otherwise,
        } = *content
        {
            return self.if_expr(If::new(condition, then, otherwise), node, want);
        }
        if let Expr::IfLet {
            pattern,
            value,
            then,
            otherwise,
        } = *content
        {
            let expr = IfLet::new(pattern, value, then, otherwise);
            return self.if_let_expr(expr, node, want);
        }
        self.unifier.types.primitive(Primitive::Never)
    }

    fn if_expr(&mut self, expr: If, node: NodeId, want: Option<Want>) -> TyId {
        let bool = self.want_bool(Because::Condition);
        self.expr(expr.condition, Some(bool));
        let first = Branch {
            fit: None,
            block: expr.then,
        };
        self.branches(first, expr.otherwise, node, want)
    }

    fn if_let_expr(&mut self, expr: IfLet, node: NodeId, want: Option<Want>) -> TyId {
        let first = Branch {
            fit: Some(self.compared(expr.pattern, expr.value, ChoiceKind::IfLet, node)),
            block: expr.then,
        };
        self.branches(first, expr.otherwise, node, want)
    }

    /// A variable without a type can only be in code whose pattern was never reached.
    pub(crate) fn lost_variable(&mut self, node: NodeId) -> TyId {
        let error = self.error;
        let error = error.unwrap_or_else(|| self.broken(node, "a variable has no type"));
        self.poison(error)
    }

    fn hole(&mut self, name: Option<Symbol>, node: NodeId, want: Option<Want>) -> TyId {
        let ty = match want {
            Some(want) => want.ty,
            None => self.unifier.variable(VariableKind::Any, Origin::Hole, node),
        };
        let visible = self.visible.clone();
        let allowed = self.allowed_here();
        self.holes.push(Hole {
            name,
            ty,
            node,
            visible,
            allowed,
        });
        ty
    }

    fn tuple(&mut self, elements: &[ExprId], want: Option<Want>) -> TyId {
        if elements.is_empty() {
            return self.unifier.types.primitive(Primitive::Unit);
        }
        let wanted = match want.map(|want| (want, self.unifier.get(want.ty))) {
            Some((want, Ty::Tuple(parts))) if parts.len() == elements.len() => {
                let parts = parts.iter();
                parts
                    .map(|ty| Some(Want { ty: *ty, ..want }))
                    .collect::<Vec<_>>()
            }
            _ => vec![None; elements.len()],
        };
        let pairs = elements.iter().zip(wanted);
        let parts = pairs.map(|(element, want)| self.expr(*element, want));
        let parts = parts.collect();
        self.unifier.types.add(Ty::Tuple(parts))
    }

    /// Runs `check` and forgets the variables that it declares.
    pub(crate) fn scoped<T>(&mut self, check: impl FnOnce(&mut Self) -> T) -> T {
        let count = self.visible.len();
        let result = check(self);
        self.visible.truncate(count);
        result
    }

    fn block(
        &mut self,
        statements: &[Statement],
        value: Option<ExprId>,
        node: NodeId,
        want: Option<Want>,
    ) -> TyId {
        self.scoped(|checker| {
            let first = checker.later.len();
            for statement in statements {
                checker.statement(*statement);
                checker.check_decided_closures();
            }
            let ty = checker.block_value(value, node, want);
            checker.check_closures_from(first);
            ty
        })
    }

    fn block_value(&mut self, value: Option<ExprId>, node: NodeId, want: Option<Want>) -> TyId {
        if let Some(value) = value {
            // At the end of code without a value, `echo` is a statement (PRG-77).
            let is_shown = self.is_echo(value)
                && want.is_some_and(|want| self.unifier.is(want.ty, Primitive::Unit));
            if !is_shown {
                return self.expr(value, want);
            }
            self.expr(value, None);
            self.found.dropped.push(value);
        }
        let unit = self.unifier.types.primitive(Primitive::Unit);
        match want {
            Some(want) if self.unifier.unify(want.ty, unit).is_err() => {
                let ty = self.writer().text(want.ty);
                self.fail_missing_value(node, &ty)
            }
            _ => unit,
        }
    }

    fn statement(&mut self, statement: Statement) {
        match statement {
            Statement::Let {
                pattern,
                annotation,
                value,
                otherwise: None,
            } => self.let_(pattern, annotation, value),
            Statement::Let {
                pattern,
                annotation,
                value,
                otherwise: Some(otherwise),
            } => {
                let ty = self.let_value(pattern, annotation, value);
                self.let_else(pattern, ty, otherwise);
            }
            Statement::Defer(value) => self.defer(value),
            Statement::Expression(value) => {
                // Each branch of an `if` or a `match` is a statement as well.
                let want = self.passes_on(value).then(|| Want {
                    ty: self.unifier.types.primitive(Primitive::Unit),
                    because: Because::Statement,
                });
                let ty = self.expr(value, want);
                self.check_not_ignored(value, ty);
            }
        }
    }

    pub(crate) fn candidate(&self, pattern: PatternId, counts: Counts) -> Candidate {
        Candidate {
            pattern,
            node: self.body.patterns[pattern].node,
            counts,
        }
    }

    /// Checks the value that a pattern may fit.
    pub(crate) fn compared(
        &mut self,
        pattern: PatternId,
        value: ExprId,
        kind: ChoiceKind,
        node: NodeId,
    ) -> Fit {
        let ty = self.compared_value(value, &[pattern]);
        self.choices.push(Choice {
            ty,
            kind,
            options: vec![self.candidate(pattern, Counts::Always)],
            node,
        });
        Fit { pattern, ty }
    }

    /// Checks the blocks of an `if`. The variables of the pattern are visible only in the first one.
    // [EXP-17], [EXP-18]
    fn branches(
        &mut self,
        Branch { fit, block: then }: Branch,
        otherwise: Option<ExprId>,
        node: NodeId,
        want: Option<Want>,
    ) -> TyId {
        let unit = self.unifier.types.primitive(Primitive::Unit);
        let no_else = Want {
            ty: unit,
            because: Because::NoElse,
        };
        let want = if let (Some(want), None) = (want, otherwise)
            && self.unifier.unify(want.ty, unit).is_err()
        {
            let ty = self.writer().text(want.ty);
            let message =
                format!("without `else`, this `if` has no value, but it should be `{ty}`");
            let location = self.place(node);
            let edit = Edit::Insert {
                location,
                side: Edge::After,
                text: " else { todo() }".to_owned(),
            };
            let report = Report::new(SpecRule::EXP_18, location, message);
            self.report(report.fix(Fix::new("add an `else`", edit)));
            Some(want)
        } else if otherwise.is_none() {
            Some(no_else)
        } else {
            want
        };
        let before = self.resumed();
        let first = self.scoped(|checker| {
            if let Some(Fit { pattern, ty }) = fit {
                checker.pattern(pattern, ty);
            }
            checker.expr(then, want)
        });
        self.forget_after_error(then, before);
        if let Some(otherwise) = otherwise {
            let want = want.or_else(|| self.same_as(then, first));
            let in_first = self.resumed();
            self.set_resumed(before);
            let second = self.expr(otherwise, want);
            self.forget_after_error(otherwise, before);
            self.set_resumed(in_first.or_else(|| self.resumed()));
            return if self.unifier.is(first, Primitive::Never) {
                second
            } else {
                first
            };
        }
        want.map_or(unit, |want| want.ty)
    }

    /// All branches need the type of the first one, unless that one never finishes.
    pub(crate) fn same_as(&self, first: ExprId, ty: TyId) -> Option<Want> {
        let is_never = self.unifier.is(ty, Primitive::Never);
        (!is_never).then_some(Want {
            ty,
            because: Because::Branch(first),
        })
    }

    fn match_(&mut self, value: ExprId, arms: &[Arm], node: NodeId, want: Option<Want>) -> TyId {
        let patterns: Vec<_> = arms.iter().map(|arm| arm.pattern).collect();
        let ty = self.compared_value(value, &patterns);
        let mut want = want;
        let mut result = None;
        let before = self.resumed();
        let mut resumed = before;
        for arm in arms {
            self.set_resumed(before);
            self.scoped(|checker| {
                checker.pattern(arm.pattern, ty);
                if let Some(guard) = arm.guard {
                    checker.guard(guard);
                }
                let found = checker.expr(arm.value, want);
                checker.forget_after_error(arm.value, before);
                want = want.or_else(|| checker.same_as(arm.value, found));
                if result.is_none_or(|result| checker.unifier.is(result, Primitive::Never)) {
                    result = Some(found);
                }
            });
            resumed = resumed.or_else(|| self.resumed());
        }
        self.set_resumed(resumed);
        let options = arms.iter().map(|arm| {
            let counts = if arm.guard.is_some() {
                Counts::Sometimes
            } else {
                Counts::Always
            };
            self.candidate(arm.pattern, counts)
        });
        let choice = Choice {
            kind: ChoiceKind::Match,
            options: options.collect(),
            ty,
            node,
        };
        self.choices.push(choice);
        result.unwrap_or_else(|| self.unifier.types.primitive(Primitive::Never))
    }

    /// The condition of an arm, which has no effects (EXP-14).
    fn guard(&mut self, condition: ExprId) {
        let bool = self.want_bool(Because::Condition);
        let pure = self.unifier.types.pure();
        self.in_function(pure, Limit::Guard, |checker| {
            checker.without_resume(Impossible::Guard, |checker| {
                checker.expr(condition, Some(bool))
            })
        });
    }
}
