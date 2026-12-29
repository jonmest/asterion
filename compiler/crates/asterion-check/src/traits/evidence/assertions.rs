//! What a failed `assert` and a `panic` say (MOD-23, MODE-26).

use asterion_resolve::{Argument, BinaryOperator, Expr, ExprId, PackageId, Primitive};
use asterion_span::NodeId;

use crate::checked::{Evidence, Placed, Use};
use crate::checker::Checker;
use crate::found::PlacedAt;
use crate::traits::search::Search;
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    /// Notes what each call of `assert` from the prelude calls when its condition is false, so
    /// that the message says which assertion it is and, for a comparison of values that implement
    /// `Debug`, what they are (MOD-23). The same for `panic` outside of the standard library, so
    /// that the message says where it is (MODE-26).
    pub(crate) fn note_placed_calls(&mut self) {
        self.note_placed_library_calls();
        self.note_holes();
        let assert = self.context.prelude_function("assert");
        let panic = self.context.prelude_function("panic");
        let modules = self.context.program().modules;
        let is_library = modules.package_of(self.item.file) == PackageId::LIBRARY;
        let mut calls = Vec::new();
        for (id, expr) in self.body.expressions.iter() {
            if let Expr::Call {
                function,
                arguments,
            } = &expr.content
                && let Expr::Function(item) = self.body.expressions[*function].content
                && let [Argument { value, .. }] = &arguments[..]
            {
                calls.push((id, item, *value));
            }
        }
        for (id, item, argument) in calls {
            let node = self.node(id);
            let placed = if Some(item) == assert {
                self.sides(argument, node)
            } else if Some(item) == panic && !is_library {
                self.plain_use("panic_at", node).map(Placed::Panic)
            } else {
                None
            };
            if let Some(placed) = placed {
                self.found.placed.push(PlacedAt { id, placed });
            }
        }
    }

    /// What a call of `assert` calls when its condition is false, or the first of several that `&&` joins. Notes
    /// that of the others.
    fn sides(&mut self, condition: ExprId, node: NodeId) -> Option<Placed> {
        let mut sides = self.body.sides(condition).into_iter();
        let first = sides.next().and_then(|side| self.assertion(side, node));
        for id in sides {
            if let Some(placed) = self.assertion(id, node) {
                self.found.sides.push(PlacedAt { id, placed });
            }
        }
        first
    }

    /// The same for one condition.
    fn assertion(&mut self, condition: ExprId, node: NodeId) -> Option<Placed> {
        if let Some(ty) = self.compared_type(condition) {
            let function = if self.is_in_test() {
                "comparison_in_test_failed"
            } else {
                "comparison_failed"
            };
            if let Some(used) = self.shown(function, ty, node) {
                return Some(Placed::Comparison(used));
            }
        }
        // A program would only get larger.
        if self.is_in_test()
            && let Some(asked) = self.body.asked(condition)
            && let Some(ty) = self.found.type_of(asked)
            && let Some(used) = self.shown("question_failed", ty, node)
        {
            return Some(Placed::Asked(used));
        }
        let used = self.plain_use("assertion_failed", node);
        used.map(Placed::Assertion)
    }

    /// The use of a function of the prelude without type parameters.
    fn plain_use(&self, name: &str, node: NodeId) -> Option<Use> {
        let item = self.context.prelude_function(name)?;
        Some(Use {
            item,
            arguments: Box::default(),
            evidence: Box::default(),
            node,
        })
    }

    /// The type of the values that a condition compares, if it is a comparison.
    fn compared_type(&self, condition: ExprId) -> Option<TyId> {
        let Expr::Binary { operator, left, .. } = self.body.expressions[condition].content else {
            return None;
        };
        let is_comparison = matches!(
            operator,
            BinaryOperator::Equal
                | BinaryOperator::NotEqual
                | BinaryOperator::Less
                | BinaryOperator::LessOrEqual
                | BinaryOperator::Greater
                | BinaryOperator::GreaterOrEqual
        );
        is_comparison.then(|| self.found.type_of(left)).flatten()
    }

    /// The use of a function of the prelude that shows values of a type in the message of an assertion, if
    /// the type implements `Debug`.
    fn shown(&mut self, function: &str, ty: TyId, node: NodeId) -> Option<Use> {
        let ty = self.unifier.resolve(ty);
        let is_known = self.unifier.error_in(ty).is_none()
            && !matches!(
                self.unifier.get(ty),
                Ty::Variable(_) | Ty::Primitive(Primitive::Never)
            );
        let item = self.context.prelude_function(function)?;
        let debug = self.context.prelude_trait("Debug")?;
        if !is_known {
            return None;
        }
        let found = Search::new(self.context, self.signature, &mut self.unifier).find(ty, debug);
        let evidence = found.ok().filter(|found| *found != Evidence::Error)?;
        Some(Use {
            item,
            arguments: [ty].into(),
            evidence: [evidence].into(),
            node,
        })
    }
}
