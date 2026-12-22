//! What was probably meant by code whose type is not the one that is needed.

use asterion_diag::Report;
use asterion_resolve::{Expr, Literal, Primitive};
use asterion_span::NodeId;

use crate::checker::Checker;
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    /// Says that numbers are not converted on their own, and which function converts.
    pub(super) fn number_advice(&self, report: Report, found: TyId, want: TyId) -> Report {
        let report = report.note("numbers are never converted on their own");
        match self.conversion_advice(found, want) {
            Some(advice) => report.note(advice),
            None => report,
        }
    }

    /// What was probably meant by the code at `node`.
    pub(super) fn advice(&mut self, want: TyId, found: TyId, node: NodeId) -> Option<String> {
        // Code that has no value, such as that of a `defer`, has no use for the value inside.
        if self.wraps(found, want)
            && !self.unifier.is(want, Primitive::Unit)
            && let Some(advice) = self.advice_for_wrapped(found)
        {
            return Some(advice);
        }
        if self.is_character(node) && self.unifier.is(want, Primitive::String) {
            let advice = "text has `\"` around it, also with one character, as in `\"a\"`";
            return Some(advice.to_owned());
        }
        if let Some(advice) = self.text_advice(found, want) {
            return Some(advice);
        }
        if self.wraps(want, found) && self.can_fail(node) {
            return Some("write `try` before the call to get its result or its error".to_owned());
        }
        let same =
            |left: TyId, right: TyId| self.unifier.resolve(left) == self.unifier.resolve(right);
        if let (Ty::Function(function), Ty::Function(wanted)) =
            (self.unifier.get(found), self.unifier.get(want))
            && function.local.len() == wanted.local.len()
            && function.parameters.len() == wanted.parameters.len()
            && let mut modes = function.local.iter().zip(&wanted.local)
            && modes.any(|(own, wanted)| !own && *wanted)
        {
            let advice = "a function that may keep an argument does not fit where that argument \
                          is `local`";
            return Some(advice.to_owned());
        }
        if let Ty::Function(function) = self.unifier.get(found)
            && same(function.result, want)
        {
            return Some("this is a function; add `(...)` to call it".to_owned());
        }
        if let Ty::Named(item, arguments) = self.unifier.get(want)
            && let [first, ..] = arguments[..]
            && same(first, found)
        {
            let wrap = match self.text(item.name).as_str() {
                "Option" => "Some",
                "Result" => "Ok",
                _ => return None,
            };
            return Some(format!("write `{wrap}(...)` around it"));
        }
        None
    }

    /// How to get the value out of an `Option` or a `Result`, which is what the type `ty` is.
    pub(crate) fn advice_for_wrapped(&self, ty: TyId) -> Option<String> {
        let Ty::Named(item, _) = self.unifier.get(ty) else {
            return None;
        };
        let advice = match self.text(item.name).as_str() {
            "Option" => {
                "the value may be missing: `.unwrap_or(...)` says what to use then, and `match` \
                 looks at both cases"
            }
            "Result" => {
                "this may be an error: `?` after it gives the value or fails, and `match` looks \
                 at both cases"
            }
            _ => return None,
        };
        Some(advice.to_owned())
    }

    fn is_character(&self, node: NodeId) -> bool {
        let mut expressions = self.body.expressions.iter();
        expressions.any(|(_, expr)| {
            expr.node == node && matches!(expr.content, Expr::Literal(Literal::Char(_)))
        })
    }

    /// Whether the code at `node` is a call of a function that can fail.
    fn can_fail(&self, node: NodeId) -> bool {
        let effects = &self.found.effects;
        effects.iter().any(|at| {
            let known = self.unifier.effects(at.ty).known;
            self.node(at.id) == node && known.iter().any(|effect| self.error_of(*effect).is_some())
        })
    }

    /// Whether `ty` is an `Option` or a `Result` with a value of the type `inside`.
    fn wraps(&self, ty: TyId, inside: TyId) -> bool {
        matches!(self.unifier.get(ty), Ty::Named(_, arguments)
        if arguments.first().is_some_and(|first| {
            self.unifier.resolve(*first) == self.unifier.resolve(inside)
        }))
    }
}
