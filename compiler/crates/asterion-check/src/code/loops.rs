//! Assignments, loops, and what leaves them (sections 2 and 5 of the expressions chapter).

use asterion_diag::Report;
use asterion_resolve::{
    Expr, ExprId, LocalId, Mutability, Pattern, PatternId, Primitive, Statement,
};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::resume::Impossible;
use crate::code::expressions::Fit;
use crate::found::TypeAt;
use crate::matches::coverage::{Choice, ChoiceKind};
use crate::matches::usefulness::Counts;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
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
                kind: ChoiceKind::Let,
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

    /// The type of the elements that the loop `id` goes through. Records the function for the next
    /// one.
    // [EXP-19]
    fn item(&mut self, id: ExprId, items: ExprId) -> TyId {
        let ty = self.expr(items, None);
        let node = self.node(items);
        // Code that never has a value fits everywhere (TYP-04), and the loop never starts.
        if let Ty::Primitive(Primitive::Never) = self.unifier.get(ty) {
            return ty;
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
        let report = report.label(self.place(declared.node), advice);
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
