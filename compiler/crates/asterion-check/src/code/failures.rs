//! `Fail.raise`, `try`, and `?` (section 5 of the effects chapter).

use asterion_diag::Report;
use asterion_resolve::{ExprId, Primitive};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker::{Checker, TypeAt};
use crate::code::calls::Callable;
use crate::code::effects::{Performed, Scope};
use crate::types::mismatch::Want;
use crate::types::ty::{Row, Ty, TyId};
use crate::types::unify::{Comparison, Origin, VariableKind};
use crate::types::written;

impl Checker<'_, '_> {
    /// `Fail.raise`
    pub(crate) fn operation(&mut self, effect: ItemId, node: NodeId) -> Result<Callable, TyId> {
        if self.context.fail() != Some(effect) {
            let message = written::not_supported("effects other than `Fail` are");
            return Err(self.fail(SpecRule::EFF_03, node, message));
        }
        let error = self.only_error().unwrap_or_else(|| {
            let origin = Origin::Generic {
                name: self.context.program().symbols.intern("E"),
                of: effect.name,
            };
            self.unifier.variable(VariableKind::Any, origin, node)
        });
        Ok(Callable {
            name: None,
            parameters: Box::new([error]),
            names: None,
            result: self.unifier.types.primitive(Primitive::Never),
            row: self.failure(effect, error),
        })
    }

    /// `{Fail[X]}`
    fn failure(&mut self, fail: ItemId, error: TyId) -> TyId {
        let effect = self.unifier.types.add(Ty::Effect(fail, Box::new([error])));
        self.unifier.types.add(Ty::Row(Row::sorted(vec![effect])))
    }

    /// The type of the error, if the code here can only fail with one.
    fn only_error(&mut self) -> Option<TyId> {
        let mut errors = Vec::new();
        for scope in self.scopes.iter().rev() {
            match scope {
                Scope::Try { error, .. } => errors.push((*error)?),
                Scope::Function { row, .. } => {
                    let effects = self.unifier.effects(*row);
                    if effects.rest.is_some() || effects.error.is_some() {
                        return None;
                    }
                    errors.extend(effects.known.iter().filter_map(|ty| self.error_of(*ty)));
                    break;
                }
            }
        }
        let first = errors.first().copied()?;
        let is_same = |other: TyId| self.unifier.compare(first, other) == Comparison::Equal;
        errors.into_iter().all(is_same).then_some(first)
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
        self.scopes.push(Scope::Try {
            performed: Vec::new(),
            error,
        });
        let ok = self.expr(value, wanted.map(|(ok, _)| ok));
        let Some(Scope::Try { performed, .. }) = self.scopes.pop() else {
            let error = self.broken(node, "a `try` is lost");
            return self.poison(error);
        };
        let error = self.caught(&performed, error, ok, node);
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
        wanted: Option<TyId>,
        ok: TyId,
        node: NodeId,
    ) -> TyId {
        let mut errors: Vec<TyId> = wanted.into_iter().collect();
        let mut is_found = false;
        for performed in performed {
            let effects = self.unifier.effects(performed.row);
            if let Some(error) = effects.error {
                return self.poison(error);
            }
            for effect in effects.known {
                let is_same =
                    |other: &TyId| self.unifier.compare(effect, *other) == Comparison::Equal;
                let is_caught = performed.caught.iter().any(is_same);
                let Some(error) = self.error_of(effect).filter(|_| !is_caught) else {
                    continue;
                };
                // Types that can be the same are the same.
                let same = errors
                    .iter()
                    .position(|other| self.unifier.unify(*other, error).is_ok());
                is_found |= same.is_some_and(|position| position == 0) || errors.is_empty();
                if same.is_none() {
                    errors.push(error);
                }
            }
        }
        match (&errors[..], wanted) {
            (&[error, ..], Some(_)) | (&[error], None) if is_found => error,
            (&[wanted, ..], Some(_)) => {
                let wanted = self.writer().text(wanted);
                let message = format!("nothing here can fail with `{wanted}`");
                self.fail(SpecRule::EFF_19, node, message)
            }
            (&[one, other, ..], None) => {
                let ok = self.writer().text(ok);
                self.several_errors(one, other, &ok, node)
            }
            (_, _) if self.error.is_some() => self.lost_variable(node),
            (_, _) => {
                let message = "nothing here can fail, so there is nothing to catch";
                self.fail(SpecRule::EFF_30, node, message)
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
                let message = "the type of this has to be known before `?`";
                return self.needs_type(SpecRule::EFF_18, node, message);
            }
            Ty::Primitive(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Variable(_) => {
                let ty = self.writer().text(ty);
                format!("`?` needs a `Result`, but this is `{ty}`")
            }
        };
        self.fail(SpecRule::EFF_18, node, message)
    }
}
