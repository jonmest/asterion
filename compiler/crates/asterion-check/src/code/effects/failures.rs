//! `try` and `?` (section 5 of the effects chapter).

use asterion_diag::Report;
use asterion_resolve::{ExprId, Primitive, SignatureKind};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::operations::{Handled, Version};
use crate::code::effects::scopes::{Limit, Need, Performed, Scope};
use crate::found::TypeAt;
use crate::types::mismatch::Want;
use crate::types::rows::Waiting;
use crate::types::ty::{Row, Ty, TyId};
use crate::types::unify::{Comparison, VariableKind};

impl Checker<'_, '_> {
    /// `{Fail[X]}`
    fn failure(&mut self, fail: ItemId, error: TyId) -> TyId {
        let effect = self.unifier.types.add(Ty::Effect(fail, Box::new([error])));
        self.unifier.types.add(Ty::Row(Row::sorted(vec![effect])))
    }

    /// The `X` in `Fail[X]`.
    pub(crate) fn error_of(&self, effect: TyId) -> Option<TyId> {
        if let Ty::Effect(item, arguments) = self.unifier.get(effect)
            && Some(*item) == self.context.fail()
        {
            return arguments.first().copied();
        }
        None
    }

    // [EFF-19]
    pub(crate) fn try_(&mut self, id: ExprId, value: ExprId, want: Option<Want>) -> TyId {
        let node = self.node(id);
        let (Some(fail), Some(result)) = (self.context.fail(), self.context.result()) else {
            let error = self.broken(node, "the prelude has no failures");
            return self.poison(error);
        };
        let wanted = want.and_then(|want| self.wanted_parts(want, result));
        let is_known = |ty: &TyId| self.unifier.kind(*ty).is_none();
        let error = wanted.map(|(_, error)| error).filter(is_known);
        let types = &mut self.unifier.types;
        let handled = Handled {
            effect: fail,
            version: error.map(|error| types.add(Ty::Effect(fail, Box::new([error])))),
        };
        self.scopes.push(Scope::Handler {
            performed: Vec::new(),
            handled: vec![handled],
            is_deferred: false,
        });
        let ok = self.expr(value, wanted.map(|(ok, _)| ok));
        let Some(Scope::Handler { performed, .. }) = self.scopes.pop() else {
            let error = self.broken(node, "a `try` is lost");
            return self.poison(error);
        };
        let error = self.caught(&performed, handled, ok, node);
        let effect = Ty::Effect(fail, Box::new([error]));
        let effect = self.unifier.types.add(effect);
        self.found.caught.push(TypeAt { id, ty: effect });
        for mut performed in performed {
            performed.caught.push(effect);
            self.pass_on(performed);
        }
        self.unifier
            .types
            .add(Ty::Named(result, Box::new([ok, error])))
    }

    /// The types in the `Result` that is wanted, if it is one.
    fn wanted_parts(&self, want: Want, result: ItemId) -> Option<(Want, TyId)> {
        if let Ty::Named(item, parts) = self.unifier.get(want.ty)
            && *item == result
            && let &[ok, error] = &parts[..]
        {
            return Some((Want { ty: ok, ..want }, error));
        }
        None
    }

    /// The type of the error that `try` catches.
    fn caught(
        &mut self,
        performed: &[Performed],
        handled: Handled,
        ok: TyId,
        node: NodeId,
    ) -> TyId {
        let error = |checker: &Self, effect| checker.error_of(effect).unwrap_or(effect);
        match (self.version(performed, handled), handled.version) {
            (Version::Found(effect), _) => error(self, effect),
            (Version::Unknown(error), _) => error,
            (Version::Several(one, other), _) => {
                let (one, other) = (error(self, one), error(self, other));
                let ok = self.writer().text(ok);
                self.several_errors(one, other, &ok, node)
            }
            (Version::Missing, Some(_)) if self.failed.is_some() => self.lost_variable(node),
            (Version::Missing, Some(wanted)) => {
                let wanted = self.writer().text(error(self, wanted));
                let message = format!("nothing here can fail with `{wanted}`");
                let advice = format!("remove `try`, or write code that can fail with `{wanted}`");
                let report = Report::new(SpecRule::EFF_19, self.place(node), message).note(advice);
                let error = self.report(report);
                self.poison(error)
            }
            (Version::Missing, None) if self.error.is_some() => self.lost_variable(node),
            (Version::Missing, None) => {
                let message = "nothing here can fail, so there is nothing to catch";
                let report =
                    Report::new(SpecRule::EFF_30, self.place(node), message).note("remove `try`");
                let error = self.report(report);
                self.poison(error)
            }
        }
    }

    fn several_errors(&mut self, one: TyId, other: TyId, ok: &str, node: NodeId) -> TyId {
        let (one, other) = self.writer().both(one, other);
        let message = format!("this can fail with `{one}` and with `{other}`");
        let advice =
            format!("write down which one to catch, as in `let x: Result[{ok}, {one}] = ...`");
        let place = self.place(node);
        let error = self.report(Report::new(SpecRule::EFF_19, place, message).note(advice));
        self.poison(error)
    }

    // [EFF-18]
    pub(crate) fn question(&mut self, id: ExprId, value: ExprId) -> TyId {
        let node = self.node(id);
        let (Some(fail), Some(result)) = (self.context.fail(), self.context.result()) else {
            let error = self.broken(node, "the prelude has no failures");
            return self.poison(error);
        };
        let ty = self.expr(value, None);
        self.find_out(ty, node);
        let message = match self.unifier.get(ty) {
            Ty::Named(item, parts) if *item == result => {
                let &[ok, error] = &parts[..] else {
                    let error = self.broken(node, "a `Result` has two type arguments");
                    return self.poison(error);
                };
                let row = self.failure(fail, error);
                self.perform(id, row, None);
                return ok;
            }
            Ty::Error(_) | Ty::Primitive(Primitive::Never) => return ty,
            Ty::Variable(_) if self.unifier.kind(ty) == Some(VariableKind::Any) => {
                return self.needs_type(SpecRule::EFF_18, node, ty, " before `?`");
            }
            Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Variable(_) => {
                let text = self.writer().text(ty);
                let message = format!("`?` needs a `Result`, but this is `{text}`");
                let is_option = matches!(
                    self.unifier.get(ty),
                    Ty::Named(item, _) if Some(*item) == self.context.option()
                );
                if is_option {
                    let report = Report::new(SpecRule::EFF_18, self.place(node), message);
                    let advice = "for an `Option`, write `value.ok_or(error)?` to turn it into a \
                                  `Result`, or `value.or_fail(error)` to fail on `None`";
                    let error = self.report(report.note(advice));
                    return self.poison(error);
                }
                message
            }
        };
        self.fail(SpecRule::EFF_18, node, message)
    }

    /// Reports effects of a test that it has to handle itself (MOD-23).
    pub(crate) fn only_failures(&mut self, performed: &mut Performed) {
        for effect in self.unifier.effects(performed.row).known {
            let is_failure = self.error_of(effect).is_some();
            let is_same = |other: &TyId| self.unifier.compare(effect, *other) == Comparison::Equal;
            if is_failure || performed.caught.iter().any(is_same) {
                continue;
            }
            let need = Need {
                performed: performed.clone(),
                to: performed.row,
                limit: Limit::Test,
                waiting: Waiting::No,
            };
            self.report_missing_effect(effect, &need);
            performed.caught.push(effect);
        }
    }

    /// Looks for effects of a test that were not known before.
    pub(crate) fn check_effects_of_test(&mut self) {
        if self.signature.kind != SignatureKind::Test || self.error.is_some() {
            return;
        }
        if let Some(row) = self.found.row {
            self.only_failures(&mut Performed {
                row,
                caught: Vec::new(),
                name: None,
                operation: None,
                node: self.node(self.body.value),
            });
        }
    }
}
