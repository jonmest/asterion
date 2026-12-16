//! `[a, ..rest]` in expressions and patterns (EXP-49). The prelude declares `List`.

use asterion_diag::Report;
use asterion_resolve::{ExprId, Pattern, PatternId};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Origin, VariableKind};
use crate::types::written;

impl Checker<'_, '_> {
    /// `[a, b]` or `[a, ..rest]`
    pub(crate) fn list(
        &mut self,
        elements: &[ExprId],
        rest: Option<ExprId>,
        node: NodeId,
        want: Option<Want>,
    ) -> TyId {
        let wanted = want.and_then(|want| self.element_of(want.ty));
        let is_list = wanted.is_some() || rest.is_some();
        if !is_list {
            let message = written::not_supported("arrays are");
            let report = Report::new(SpecRule::EXP_42, self.place(node), message);
            let advice =
                "where a list is expected, this creates one, as in `let a: List[i32] = [1]`";
            let error = self.report(report.note(advice));
            return self.poison(error);
        }
        let element = wanted.unwrap_or_else(|| self.unknown_element(node));
        let first = elements.first().filter(|_| wanted.is_none());
        for id in elements {
            let before = first.filter(|first| *first != id);
            let because = Because::Element(before.copied());
            let ty = element;
            self.expr(*id, Some(Want { ty, because }));
        }
        let list = self.list_of(element, node);
        if let Some(rest) = rest {
            let because = Because::Rest;
            self.expr(rest, Some(Want { ty: list, because }));
        }
        list
    }

    pub(crate) fn list_pattern(
        &mut self,
        elements: &[PatternId],
        rest: Option<PatternId>,
        ty: TyId,
        node: NodeId,
    ) {
        let element = match self.element_of(ty) {
            Some(element) => element,
            None => self.element_of_unknown(rest, ty, node),
        };
        for pattern in elements {
            self.pattern(*pattern, element);
        }
        if let Some(rest) = rest {
            self.pattern(rest, ty);
        }
    }

    /// The type of the elements of a value that is not known to be a list.
    fn element_of_unknown(&mut self, rest: Option<PatternId>, ty: TyId, node: NodeId) -> TyId {
        if let Ty::Error(_) = self.unifier.get(ty) {
            return ty;
        }
        let is_unknown = self.unifier.kind(ty) == Some(VariableKind::Any);
        let rest = rest.map(|rest| &self.body.patterns[rest].content);
        if is_unknown && !matches!(rest, Some(Pattern::Variable(..))) {
            let message = "the type of this has to be known, because it can be a list or an array";
            return self.needs_type(SpecRule::TYP_41, node, message);
        }
        let element = self.unknown_element(node);
        let list = self.list_of(element, node);
        self.fit(list, ty, node);
        element
    }

    /// The type of the elements, if `ty` is a list.
    fn element_of(&self, ty: TyId) -> Option<TyId> {
        let Ty::Named(item, arguments) = self.unifier.get(ty) else {
            return None;
        };
        let is_list = Some(*item) == self.context.list().map(|list| list.item);
        arguments.first().copied().filter(|_| is_list)
    }

    fn unknown_element(&mut self, node: NodeId) -> TyId {
        let kind = VariableKind::Any;
        self.unifier.variable(kind, Origin::Element, node)
    }

    fn list_of(&mut self, element: TyId, node: NodeId) -> TyId {
        if let Some(list) = self.context.list() {
            let list = Ty::Named(list.item, [element].into());
            return self.unifier.types.add(list);
        }
        let error = self.broken(node, "the prelude has no lists");
        self.poison(error)
    }
}
