//! Assignments, loops, and what leaves them (sections 2 and 5 of the expressions chapter).

use asterion_diag::Report;
use asterion_resolve::{Expr, ExprId, Mutability, Primitive};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::resume::Impossible;
use crate::code::expressions::Fit;
use crate::matches::coverage::ChoiceKind;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::TyId;

impl Checker<'_, '_> {
    pub(crate) fn control(&mut self, id: ExprId, node: NodeId) -> TyId {
        let unit = self.unifier.types.primitive(Primitive::Unit);
        let content = &self.body.expressions[id].content;
        if let Expr::While { condition, body } = *content {
            self.without_resume(Impossible::Loop, |checker| {
                let bool = checker.want_bool(Because::Condition);
                checker.expr(condition, Some(bool));
                checker.round(body);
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
                    checker.round(body);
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
        if let Expr::For { .. } = content {
            return self.no(SpecRule::EXP_19, "`for` loops are", node);
        }
        self.unifier.types.primitive(Primitive::Never)
    }

    /// The block of a loop.
    // [EXP-19], [EXP-20]
    fn round(&mut self, body: ExprId) {
        let want = Want {
            ty: self.unifier.types.primitive(Primitive::Unit),
            because: Because::Loop,
        };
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
            self.fail(SpecRule::EXP_07, self.node(place), message);
            return false;
        };
        let local = self.body.locals[local];
        if local.mutability == Mutability::Mutable {
            return true;
        }
        let name = self.text(local.name);
        let message = format!("`{name}` cannot be changed");
        let report = Report::new(SpecRule::EXP_07, self.place(self.node(place)), message);
        let advice = format!("write `mut {name}` to allow it");
        let report = report.label(self.place(local.node), advice);
        self.report(report);
        true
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
