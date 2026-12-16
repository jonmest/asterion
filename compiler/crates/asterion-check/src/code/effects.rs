//! What code can do besides having a result (sections 2 and 3 of the effects chapter).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::ExprId;
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::{Checker, TypeAt};
use crate::types::rows::{Inclusion, Waiting, When};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Mismatch;

/// What happens to the effects of some code.
pub(crate) enum Scope {
    /// They have to be among the effects of a function.
    Function { row: TyId, limit: Limit },
    /// `try` catches one, and the others go on.
    Try {
        performed: Vec<Performed>,
        /// The type of the error, if the code around it says so.
        error: Option<TyId>,
    },
}

/// Why code can only have certain effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Limit {
    /// The signature of the function lists them.
    Signature,
    /// The code around a closure, or the closure itself, says which ones it can have.
    Closure,
    /// A top-level value has none.
    Constant,
    /// The condition of an arm has none.
    Guard,
    /// A function is used as a value with another type.
    Value,
}

/// Effects of one piece of code.
#[derive(Debug, Clone)]
pub(crate) struct Performed {
    pub(crate) row: TyId,
    /// Effects that were caught.
    pub(crate) caught: Vec<TyId>,
    /// What was called.
    name: Option<Symbol>,
    node: NodeId,
}

/// Effects that have to be among others.
pub(crate) struct Need {
    performed: Performed,
    to: TyId,
    limit: Limit,
    waiting: Waiting,
}

impl Checker<'_, '_> {
    /// Checks code whose effects have to be among those of `row`.
    pub(crate) fn in_function<T>(
        &mut self,
        row: TyId,
        limit: Limit,
        check: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.scopes.push(Scope::Function { row, limit });
        let result = check(self);
        self.scopes.pop();
        result
    }

    /// Adds the effects of a call to those of the code around it (EFF-03, EFF-06).
    pub(crate) fn perform(&mut self, id: ExprId, row: TyId, name: Option<Symbol>) {
        let effects = self.unifier.effects(row);
        if !effects.known.is_empty() || effects.rest.is_some() {
            self.found.effects.push(TypeAt { id, ty: row });
            self.pass_on(Performed {
                row,
                caught: Vec::new(),
                name,
                node: self.node(id),
            });
        }
    }

    pub(crate) fn pass_on(&mut self, new: Performed) {
        match self.scopes.last_mut() {
            Some(Scope::Try { performed, .. }) => performed.push(new),
            Some(Scope::Function { row, limit }) => {
                let need = Need {
                    to: *row,
                    limit: *limit,
                    performed: new,
                    waiting: Waiting::No,
                };
                self.include(need, When::Early);
            }
            None => {}
        }
    }

    /// Compares the effects of a function that is used as a value with those that its type should
    /// have.
    pub(crate) fn pass(&mut self, from: TyId, to: TyId, node: NodeId) -> Result<(), Mismatch> {
        let included = self.unifier.include(Inclusion {
            from,
            except: &[],
            to,
            when: When::Early,
        })?;
        if !included.missing.is_empty() {
            return Err(Mismatch::Different);
        }
        if included.waiting != Waiting::No {
            self.needs.push(Need {
                performed: Performed {
                    row: from,
                    caught: Vec::new(),
                    name: None,
                    node,
                },
                to,
                limit: Limit::Value,
                waiting: included.waiting,
            });
        }
        Ok(())
    }

    fn include(&mut self, mut need: Need, when: When) {
        let inclusion = Inclusion {
            from: need.performed.row,
            except: &need.performed.caught,
            to: need.to,
            when,
        };
        let Ok(included) = self.unifier.include(inclusion) else {
            let message = "the effects here are too large to compare";
            self.fail(SpecRule::ARC_20, need.performed.node, message);
            return;
        };
        for effect in included.missing {
            self.report_missing_effect(effect, &need);
            // Once is enough.
            need.performed.caught.push(effect);
        }
        if included.waiting != Waiting::No {
            need.waiting = included.waiting;
            self.needs.push(need);
        }
    }

    /// Compares the effects that had to wait. Adding effects to one function can add them to others,
    /// so this goes on until nothing changes.
    pub(crate) fn settle_effects(&mut self) {
        for when in [When::Early, When::Last] {
            loop {
                let before = self.unifier.bindings;
                for need in mem::take(&mut self.needs) {
                    self.include(need, when);
                }
                if self.unifier.bindings == before {
                    break;
                }
            }
        }
        for need in mem::take(&mut self.needs) {
            if need.waiting == Waiting::ForTypes && self.error.is_none() {
                let message = "it is not clear which of the effects of this function is meant";
                self.fail(SpecRule::EFF_03, need.performed.node, message);
            }
        }
    }

    fn report_missing_effect(&mut self, effect: TyId, need: &Need) {
        let text = self.writer().text(effect);
        let subject = match need.performed.name {
            Some(name) => format!("`{}`", self.text(name)),
            None => "this".to_owned(),
        };
        let can = match self.error_of(effect) {
            Some(error) => format!("{subject} can fail with `{}`", self.writer().text(error)),
            None => format!("{subject} can have any effect of `{text}`"),
        };
        let (rule, but, advice) = match need.limit {
            Limit::Signature => {
                let function = self.text(self.item.name);
                let has_none = self.unifier.effects(need.to).known.is_empty();
                let add = if has_none && matches!(self.unifier.get(effect), Ty::Param(_)) {
                    format!("write `/ {text}` after the type of the result")
                } else if has_none {
                    format!("write `/ {{{text}}}` after the type of the result")
                } else {
                    format!("add `{text}` to the effects of `{function}`")
                };
                let but = format!("the type of `{function}` does not say so");
                (SpecRule::EFF_06, but, add)
            }
            Limit::Closure => (
                SpecRule::EFF_06,
                "this closure should not".to_owned(),
                "catch the failure with `try`".to_owned(),
            ),
            Limit::Value => (
                SpecRule::EFF_09,
                "it should not here".to_owned(),
                "catch the failure with `try`, in a closure".to_owned(),
            ),
            Limit::Constant => (
                SpecRule::EFF_06,
                "a value outside of functions cannot".to_owned(),
                "catch the failure with `try`".to_owned(),
            ),
            Limit::Guard => (
                SpecRule::EXP_14,
                "the condition of an arm should not".to_owned(),
                "catch the failure with `try`".to_owned(),
            ),
        };
        let place = self.place(need.performed.node);
        self.report(Report::new(rule, place, format!("{can}, but {but}")).note(advice));
    }
}
