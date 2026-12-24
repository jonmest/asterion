//! `[a, b]` and `[a, ..rest]` in expressions and patterns, and `items[i]` (EXP-49, EXP-42). The
//! prelude declares `List`.

use asterion_diag::Report;
use asterion_resolve::{
    BinaryOperator, Expr, ExprId, Pattern, PatternId, Primitive, UnaryOperator,
};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Origin, VariableKind};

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
        if wanted.is_none() && rest.is_none() {
            return self.array(elements, node, want);
        }
        let element = self.elements(elements, wanted, node);
        let list = self.list_of(element, node);
        if let Some(rest) = rest {
            let because = Because::Rest;
            self.expr(rest, Some(Want { ty: list, because }));
        }
        list
    }

    /// `[a, b]` where no list is expected.
    fn array(&mut self, elements: &[ExprId], node: NodeId, want: Option<Want>) -> TyId {
        let wanted = want.and_then(|want| match *self.unifier.get(want.ty) {
            Ty::Array(element) => Some(element),
            Ty::Error(_)
            | Ty::Primitive(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Variable(_) => None,
        });
        if let Some(want) = want
            && let Ty::Error(_) = self.unifier.get(want.ty)
        {
            for element in elements {
                self.expr(*element, Some(want));
            }
            return want.ty;
        }
        let element = self.elements(elements, wanted, node);
        self.unifier.types.add(Ty::Array(element))
    }

    /// Checks elements, and returns their type. If nothing else says what it is, the first one does.
    /// Variants that are written by name alone wait for the others, which can say what type they
    /// belong to (TYP-40).
    fn elements(&mut self, elements: &[ExprId], wanted: Option<TyId>, node: NodeId) -> TyId {
        let ty = wanted.unwrap_or_else(|| self.unknown_element(node));
        let elements = if self.unifier.variables_in(ty).is_empty() {
            elements.to_vec()
        } else {
            let (waiting, first): (Vec<ExprId>, Vec<ExprId>) = elements
                .iter()
                .partition(|element| self.waits_for_type(**element));
            first.into_iter().chain(waiting).collect()
        };
        let first = elements.first().filter(|_| wanted.is_none());
        for id in &elements {
            let before = first.filter(|first| *first != id);
            let because = Because::Element(before.copied());
            self.expr(*id, Some(Want { ty, because }));
        }
        ty
    }

    // [EXP-42]
    pub(crate) fn index(&mut self, value: ExprId, position: ExprId, node: NodeId) -> TyId {
        let array = self.expr(value, None);
        let array = self.plain(value, array);
        self.find_out(array, self.node(value));
        let ty = self.unifier.types.primitive(Primitive::Usize);
        let is_range = matches!(
            self.body.expressions[position].content,
            Expr::Binary {
                operator: BinaryOperator::Range | BinaryOperator::RangeInclusive,
                ..
            }
        );
        if self.is_negative(position)
            && let Ty::Array(_) = self.unifier.get(array)
        {
            return self.no_position(
                position,
                "a position is counted from the start, so it is never below 0",
                "the last element is `items.last()`, and `items.take_last(count)` gives several",
            );
        }
        let because = Because::Position;
        let want = Want { ty, because };
        let is_map = self.is_map(array);
        self.expr(position, Some(want).filter(|_| !is_range && !is_map));
        if is_range && let Ty::Array(_) = self.unifier.get(array) {
            return self.no_position(
                position,
                "a position is one number, and this is a range",
                "a part of an array is `items.slice(from, to)`",
            );
        }
        if let Ty::Array(element) = *self.unifier.get(array) {
            self.check_position_in_array(value, position, node);
            return element;
        }
        if let Ty::Error(_) = self.unifier.get(array) {
            return array;
        }
        if self.unifier.kind(array) == Some(VariableKind::Any) {
            if let Some(element) = self.find_out_array(array, node) {
                return element;
            }
            return self.needs_type(SpecRule::EXP_42, self.node(value), array, " before `[`");
        }
        let found = self.writer().text(array);
        let message = format!("only an `Array` has elements with positions, and this is `{found}`");
        let Some(advice) = self.advice_for_elements(array) else {
            return self.fail(SpecRule::EXP_42, node, message);
        };
        let report = Report::new(SpecRule::EXP_42, self.place(node), message).note(advice);
        let error = self.report(report);
        self.poison(error)
    }

    fn is_map(&self, ty: TyId) -> bool {
        matches!(self.unifier.get(ty), Ty::Named(owner, _) if self.text(owner.name) == "Map")
    }

    /// What gives a part of a value that is no array.
    fn advice_for_elements(&self, ty: TyId) -> Option<&'static str> {
        if self.is_map(ty) {
            Some(
                "the value for a key is `map.get(key)`, an `Option`, or `map.get_or(key, default)`, and \
                 `map = map.insert(key, value)` gives it another one",
            )
        } else if self.unifier.is(ty, Primitive::String) {
            Some(
                "the characters of a text are `text.chars()`, an array; `take` and `skip` give a part \
                 of the text",
            )
        } else if matches!(self.unifier.get(ty), Ty::Tuple(_)) {
            Some("the parts of a tuple are `pair.0` and `pair.1`")
        } else {
            None
        }
    }

    /// Whether the code begins with a `-`.
    fn is_negative(&self, id: ExprId) -> bool {
        matches!(
            self.body.expressions[id].content,
            Expr::Unary {
                operator: UnaryOperator::Negate,
                ..
            }
        )
    }

    /// What stands between the `[` and `]` after an array is never a position.
    fn no_position(&mut self, position: ExprId, message: &str, advice: &str) -> TyId {
        let report = Report::new(SpecRule::EXP_42, self.place(self.node(position)), message);
        let error = self.report(report.note(advice));
        self.poison(error)
    }

    pub(crate) fn list_pattern(
        &mut self,
        elements: &[PatternId],
        rest: Option<PatternId>,
        ty: TyId,
        node: NodeId,
    ) {
        self.find_out(ty, node);
        let element = if let Ty::Array(element) = *self.unifier.get(ty) {
            self.no_rest_of_array(rest);
            element
        } else if let Some(element) = self.element_of(ty) {
            element
        } else {
            self.element_of_unknown(rest, ty, node)
        };
        for pattern in elements {
            self.pattern(*pattern, element);
        }
        if let Some(rest) = rest {
            self.pattern(rest, ty);
        }
    }

    /// Reports `..rest` for an array, which would copy all elements.
    fn no_rest_of_array(&mut self, rest: Option<PatternId>) {
        let Some(rest) = rest.map(|rest| &self.body.patterns[rest]) else {
            return;
        };
        if let Pattern::Variable(..) = rest.content {
            let message = "the rest of an array cannot be a variable, because it would be a copy";
            let report = Report::new(SpecRule::EXP_49, self.place(rest.node), message);
            let advice = "write `..` to ignore it, or use a `List`, as in `List.from_array(items)`";
            self.report(report.note(advice));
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
            let need = ", because it can be a list or an array";
            return self.needs_type(SpecRule::TYP_41, node, ty, need);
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

    pub(crate) fn unknown_element(&mut self, node: NodeId) -> TyId {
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
