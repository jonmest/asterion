//! `let`, assignments, loops, and what leaves them (sections 2 and 5 of the expressions chapter).

use asterion_diag::{Edge, Edit, Fix, Report};
use asterion_resolve::{
    Expr, ExprId, LocalId, Mutability, Pattern, PatternId, Primitive, Statement, TypeId,
};
use asterion_span::NodeId;
use asterion_spec::SpecRule;
use asterion_spec::library::{Known, names};

use crate::checker::Checker;
use crate::code::effects::resume::Impossible;
use crate::code::expressions::Fit;
use crate::found::TypeAt;
use crate::matches::coverage::{Choice, ChoiceKind};
use crate::matches::usefulness::Counts;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::VariableKind;

/// A type of the library whose next value is found with effects, which `next` of `Iter` cannot have.
struct Source {
    ty: Known,
    /// The function of the module that gives the next value, or `None` at the end.
    next: &'static str,
}

// [EXP-19]
const SOURCES: &[Source] = &[
    Source {
        ty: names::CHANNEL,
        next: "receive",
    },
    Source {
        ty: names::FILE_STREAM,
        next: "next",
    },
];

/// What a loop goes through: its type and its place.
#[derive(Clone, Copy)]
struct Received {
    ty: TyId,
    node: NodeId,
}

impl Checker<'_, '_> {
    pub(crate) fn let_(&mut self, pattern: PatternId, annotation: Option<TypeId>, value: ExprId) {
        if annotation.is_none() && self.wait_for_uses(pattern, value) {
            return;
        }
        let ty = self.let_value(pattern, annotation, value);
        self.pattern(pattern, ty);
        self.one_choice(pattern, ty, ChoiceKind::Let);
    }

    /// Finds the type of the value of a `let`.
    pub(crate) fn let_value(
        &mut self,
        pattern: PatternId,
        annotation: Option<TypeId>,
        value: ExprId,
    ) -> TyId {
        let want = annotation.map(|annotation| Want {
            ty: self.annotation(annotation),
            because: Because::Annotation(self.body.types[annotation].node),
        });
        self.lets.push(annotation.is_none().then_some(pattern));
        let ty = match want {
            Some(_) => self.expr(value, want),
            None => self.compared_value(value, &[pattern]),
        };
        self.lets.pop();
        ty
    }

    // [EXP-45]
    /// Reports the value of a statement that nobody uses.
    pub(crate) fn check_not_ignored(&mut self, value: ExprId, ty: TyId) {
        // `echo` shows its value, and gives it back only for code that goes on with it (PRG-77).
        if self.is_echo(value) {
            return;
        }
        let is_fine = match self.unifier.get(ty) {
            Ty::Primitive(Primitive::Unit | Primitive::Never) | Ty::Error(_) => true,
            Ty::Variable(_) => {
                let unit = self.unifier.types.primitive(Primitive::Unit);
                self.unifier.unify(ty, unit).is_ok()
            }
            Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..) => false,
        };
        if is_fine || self.report_lost(value, ty) {
            return;
        }
        let place = self.place(self.node(value));
        let message = if self.unifier.kind(ty).is_some() {
            "this number is not used".to_owned()
        } else {
            format!("this `{}` is not used", self.writer().text(ty))
        };
        let report = Report::new(SpecRule::EXP_45, place, message);
        let advice = self.ignored_advice(value, ty);
        let before = |title: String, text: String| {
            let edit = Edit::Insert {
                location: place,
                side: Edge::Before,
                text,
            };
            Fix::new(title, edit)
        };
        let variable = self.changed_variable(value, ty).map(|name| {
            let title = format!("give the new array to `{name}`");
            before(title, format!("{name} = "))
        });
        let ignored = before(
            "ignore it with `let _ = `".to_owned(),
            "let _ = ".to_owned(),
        );
        let report = variable.into_iter().fold(report.note(advice), Report::fix);
        self.report(report.fix(ignored));
    }

    /// Whether an expression is a call of `echo`.
    pub(crate) fn is_echo(&self, id: ExprId) -> bool {
        let expressions = &self.body.expressions;
        matches!(expressions[id].content, Expr::Call { function, .. }
            if matches!(expressions[function].content, Expr::Function(item)
                if self.context.is_echo(item)))
    }

    /// Checks a pattern of something other than a `let` that has to fit every value.
    pub(crate) fn only_pattern(&mut self, pattern: PatternId, ty: TyId) {
        self.pattern(pattern, ty);
        self.one_choice(pattern, ty, ChoiceKind::Parameter);
    }

    /// Checks a pattern that may not fit, and the block for the values that it does not fit.
    // [EXP-53]
    pub(crate) fn let_else(&mut self, pattern: PatternId, ty: TyId, otherwise: ExprId) {
        // The block comes first, because it does not see the variables of the pattern. What
        // follows runs only if the block did not, so a `resume` in it does not count there.
        let before = self.resumed();
        let found = self.expr(otherwise, None);
        self.set_resumed(before);
        // The result of a call such as `todo()` can have every type.
        if self.unifier.kind(found) == Some(VariableKind::Any) {
            let never = self.unifier.types.primitive(Primitive::Never);
            let _is_possible = self.unifier.unify(found, never);
        }
        if !self.never_ends(otherwise) && !matches!(self.unifier.get(found), Ty::Error(_)) {
            let place = self.place(self.node(otherwise));
            let message =
                "the code after this block would run without the variables of the pattern";
            let advice = "end the block with something that leaves: `return`, `break` or `continue` \
                          in a loop, a failure such as `Fail.raise(...)`, or `panic(...)`";
            self.report(Report::new(SpecRule::EXP_53, place, message).note(advice));
        }
        self.pattern(pattern, ty);
        self.one_choice(pattern, ty, ChoiceKind::LetElse);
    }

    fn one_choice(&mut self, pattern: PatternId, ty: TyId, kind: ChoiceKind) {
        let node = self.body.patterns[pattern].node;
        self.choices.push(Choice {
            ty,
            kind,
            options: vec![self.candidate(pattern, Counts::Always)],
            node,
        });
    }

    pub(crate) fn control(&mut self, id: ExprId, node: NodeId) -> TyId {
        let unit = self.unifier.types.primitive(Primitive::Unit);
        let content = &self.body.expressions[id].content;
        if let Expr::While { condition, body } = *content {
            self.without_resume(Impossible::Loop, |checker| {
                let bool = checker.want_bool(Because::Condition);
                checker.expr(condition, Some(bool));
                checker.round(body, Because::Loop);
            });
            return unit;
        }
        if let Expr::WhileLet {
            pattern,
            value,
            body,
        } = *content
        {
            self.without_resume(Impossible::Loop, |checker| {
                let Fit { pattern, ty } =
                    checker.compared(pattern, value, ChoiceKind::WhileLet, node);
                checker.scoped(|checker| {
                    checker.pattern(pattern, ty);
                    checker.round(body, Because::Loop);
                });
            });
            return unit;
        }
        if let Expr::Assign { place, value } = *content {
            self.assign(place, value);
            return unit;
        }
        if let Expr::Return(value) = *content {
            self.return_(value, node);
        }
        if let Expr::For {
            pattern,
            items,
            body,
        } = *content
        {
            let ty = self.item(id, items);
            self.choices.push(Choice {
                ty,
                kind: ChoiceKind::Parameter,
                options: vec![self.candidate(pattern, Counts::Always)],
                node: self.body.patterns[pattern].node,
            });
            self.without_resume(Impossible::Loop, |checker| {
                checker.scoped(|checker| {
                    checker.pattern(pattern, ty);
                    checker.round(body, Because::For);
                });
            });
            return unit;
        }
        self.unifier.types.primitive(Primitive::Never)
    }

    /// Whether a loop finds the next value of a type with effects, and not with `Iter`.
    pub(crate) fn is_source(&self, ty: &Ty) -> bool {
        self.source_of_loop(ty).is_some()
    }

    fn source_of_loop(&self, ty: &Ty) -> Option<&'static Source> {
        let Ty::Named(owner, _) = ty else {
            return None;
        };
        let mut sources = SOURCES.iter();
        sources.find(|source| self.context.module_type(source.ty) == Some(*owner))
    }

    /// The type of the elements that the loop `id` goes through. Records the function for the next
    /// one.
    // [EXP-19]
    fn item(&mut self, id: ExprId, items: ExprId) -> TyId {
        let ty = self.expr(items, None);
        let ty = self.plain(items, ty);
        let node = self.node(items);
        // Code that never has a value fits everywhere (TYP-04), and the loop never starts.
        if let Ty::Primitive(Primitive::Never) = self.unifier.get(ty) {
            return ty;
        }
        if let Some(source) = self.source_of_loop(self.unifier.get(ty)) {
            return self.received(id, source, Received { ty, node });
        }
        // `functions` keeps the last one of an expression.
        let mut next = None;
        for name in ["start", "next"] {
            let Some(item) = self.context.function_in_prelude("Iter", name) else {
                return self.fail_broken(node, "the prelude has no `Iter`");
            };
            let function = match self.function(id, item, node) {
                Ok(function) => function,
                Err(error) => return error,
            };
            if let Some(of) = function.parameters.first() {
                let because = Because::For;
                self.expect(ty, Want { ty: *of, because }, node);
            }
            self.settle_associated_types();
            next = Some(function);
        }
        let Some(next) = next else {
            return self.fail_broken(node, "the prelude has no `Iter`");
        };
        self.found.rounds.push(TypeAt {
            id,
            ty: next.result,
        });
        // A type that is too large was reported.
        if let Ty::Error(_) = self.unifier.get(next.result) {
            return next.result;
        }
        // `Option[(Item, State)]`
        if let Ty::Named(_, found) = self.unifier.get(next.result)
            && let [found] = found[..]
            && let Ty::Tuple(parts) = self.unifier.get(found)
            && let [item, _] = parts[..]
        {
            return item;
        }
        self.fail_broken(node, "`Iter.next` has another type")
    }

    /// The type of the values that the loop `id` asks a source for until there are no more.
    // [EXP-19], [EFF-23], [PRG-53]
    fn received(&mut self, id: ExprId, source: &Source, items: Received) -> TyId {
        let Received { ty, node } = items;
        let next = self.context.program().symbols.intern(source.next);
        let Some(next) = self.module_function(ty, next) else {
            return self.fail_broken(
                node,
                "the module of a source has no function for the next value",
            );
        };
        let function = match self.function(id, next, node) {
            Ok(function) => function,
            Err(error) => return error,
        };
        if let Some(of) = function.parameters.first() {
            let because = Because::For;
            self.expect(ty, Want { ty: *of, because }, node);
        }
        self.perform_at(node, id, function.row, function.name);
        // `Option[Item]`
        if let Ty::Named(_, found) = self.unifier.get(function.result)
            && let [item] = found[..]
        {
            return item;
        }
        self.fail_broken(node, "the next value of a source has another type")
    }

    /// The block of a loop.
    // [EXP-19], [EXP-20]
    fn round(&mut self, body: ExprId, because: Because) {
        let ty = self.unifier.types.primitive(Primitive::Unit);
        let want = Want { ty, because };
        self.expr(body, Some(want));
    }

    // [EXP-07]
    fn assign(&mut self, place: ExprId, value: ExprId) {
        let ty = self.expr(place, None);
        let because = Because::Assigned(place);
        let want = self.is_variable(place).then_some(Want { ty, because });
        self.expr(value, want);
    }

    /// Whether a place such as `order.lines.0` starts with a variable. Reports it if not, or if the
    /// variable cannot be changed.
    fn is_variable(&mut self, place: ExprId) -> bool {
        let mut start = place;
        while let Expr::Field { value, .. }
        | Expr::Element { value, .. }
        | Expr::Index { value, .. } = self.body.expressions[start].content
        {
            start = value;
        }
        let content = &self.body.expressions[start].content;
        if let Expr::Error(_) = content {
            return false;
        }
        let Expr::Local(local) = *content else {
            let message = "only variables can be changed";
            let report = Report::new(SpecRule::EXP_07, self.place(self.node(place)), message)
                .note("write the name of a `mut` variable on the left of `=`");
            self.report(report);
            return false;
        };
        let declared = self.body.locals[local];
        if declared.mutability == Mutability::Mutable {
            return true;
        }
        let name = self.text(declared.name);
        let message = format!("`{name}` cannot be changed");
        let report = Report::new(SpecRule::EXP_07, self.place(self.node(place)), message);
        let advice = if self.can_be_mutable(local) {
            format!("write `mut {name}` to allow it")
        } else {
            format!("`mut` cannot be written here; copy it first, as in `let mut new = {name}`")
        };
        let mut report = report.label(self.place(declared.node), advice);
        if self.can_be_mutable(local) {
            let edit = Edit::Insert {
                location: self.place(declared.node),
                side: Edge::Before,
                text: "mut ".to_owned(),
            };
            report = report.fix(Fix::new(format!("declare `{name}` with `mut`"), edit));
        }
        self.report(report);
        true
    }

    /// Whether `mut` can be written where a variable is declared: at a parameter of the function,
    /// and at a `let` with only a name (EXP-05).
    fn can_be_mutable(&self, local: LocalId) -> bool {
        let is_whole = |pattern: PatternId| {
            self.body.patterns[pattern].content == Pattern::Variable(local, None)
        };
        let mut expressions = self.body.expressions.iter();
        let is_in_let = expressions.any(|(_, expression)| {
            let Expr::Block { statements, .. } = &expression.content else {
                return false;
            };
            let mut patterns = statements.iter().filter_map(|statement| match statement {
                Statement::Let { pattern, .. } => Some(*pattern),
                Statement::Defer(_) | Statement::Expression(_) => None,
            });
            patterns.any(is_whole)
        });
        // `mut` cannot be written before `self`.
        let name = self.body.locals[local].name;
        let is_self = name == self.context.program().symbols.intern("self");
        is_in_let || (self.body.parameters.contains(&local) && !is_self)
    }

    // [EXP-22]
    fn return_(&mut self, value: Option<ExprId>, node: NodeId) {
        let Some(want) = self.results.last().copied() else {
            return;
        };
        if let Some(value) = value {
            self.expr(value, Some(want));
        } else {
            let unit = self.unifier.types.primitive(Primitive::Unit);
            self.expect(unit, want, node);
        }
    }
}
