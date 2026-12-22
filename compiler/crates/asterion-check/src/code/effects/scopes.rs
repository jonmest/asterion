//! What code can do besides having a result (sections 2 and 3 of the effects chapter).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{Expr, ExprId, SignatureKind};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::operations::Handled;
use crate::code::effects::sources::InClosure;
use crate::found::TypeAt;
use crate::types::rows::{Inclusion, Unclear, UsedParameter, Waiting, When};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Comparison, Mismatch, VariableKind};

/// What happens to the effects of some code.
pub(crate) enum Scope {
    /// They have to be among the effects of a function.
    Function {
        row: TyId,
        limit: Limit,
        /// The closure whose code it is, if it is one.
        closure: Option<ExprId>,
    },
    /// `try` or `handle` catches some, and the others go on.
    Handler {
        performed: Vec<Performed>,
        handled: Vec<Handled>,
        /// Whether this is the code of a `defer`, which catches nothing but cannot be stopped
        /// (EXP-36).
        is_deferred: bool,
    },
}

/// Why code can only have certain effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Limit {
    /// The signature of the function lists them.
    Signature,
    /// `main` leaves them out, and has those that its code has (PRG-78).
    Main,
    /// The code around a closure, or the closure itself, says which ones it can have.
    Closure,
    /// The same for a block after a call (EXP-50).
    BlockAfterCall,
    /// The same for the code after `with` (EXP-51).
    With,
    /// A top-level value has none.
    Constant,
    /// The condition of an arm has none.
    Guard,
    /// A function is used as a value with another type.
    Value,
    /// A test can fail, but handles all other effects.
    Test,
}

/// Effects of one piece of code.
#[derive(Debug, Clone)]
pub(crate) struct Performed {
    pub(crate) row: TyId,
    /// Effects that were caught.
    pub(crate) caught: Vec<TyId>,
    /// What was called.
    pub(crate) name: Option<Symbol>,
    /// The effect that it belongs to, if it is an operation.
    pub(crate) operation: Option<ItemId>,
    pub(crate) node: NodeId,
    /// The call, if it is one.
    pub(crate) call: Option<ExprId>,
}

/// Effects that have to be among others.
pub(crate) struct Need {
    pub(crate) performed: Performed,
    pub(crate) to: TyId,
    pub(crate) limit: Limit,
    waiting: Waiting,
}

/// The effects that code in one place can have.
#[derive(Debug, Default)]
pub(crate) struct Allowed {
    /// Those that `try` and `handle` around it catch.
    handled: Vec<Handled>,
    /// Those of the function or closure around it.
    row: Option<TyId>,
    /// Whether the effects cannot be listed: the function or closure can have any effect, as a
    /// test can, or the code is in a `defer`, which can have only some of them.
    is_unclear: bool,
}

impl Checker<'_, '_> {
    /// The effects that code can have here: those that are handled around it, and those of the
    /// function or closure that it is in.
    pub(crate) fn allowed_here(&self) -> Allowed {
        let mut allowed = Allowed::default();
        for scope in self.scopes.iter().rev() {
            match scope {
                Scope::Handler {
                    handled,
                    is_deferred,
                    ..
                } => {
                    allowed.handled.extend(handled);
                    allowed.is_unclear |= *is_deferred;
                }
                Scope::Function { row, .. } => {
                    allowed.row = Some(*row);
                    allowed.is_unclear |= self.unifier.effects(*row).rest.is_some();
                    break;
                }
            }
        }
        allowed
    }

    /// A sentence for the message of a hole (TYP-18). `None` if the effects are not known.
    pub(crate) fn allowed_text(&self, allowed: &Allowed) -> Option<String> {
        let writer = self.writer();
        let mut names = Vec::new();
        for handled in &allowed.handled {
            let name = match handled.version {
                Some(version) => writer.text(version),
                None => self.text(handled.effect.name),
            };
            names.push(format!("`{name}`"));
        }
        let effects = self.unifier.effects(allowed.row?);
        // A list of only some of the effects would say that the others are not allowed.
        if effects.error.is_some() || allowed.is_unclear {
            return None;
        }
        for effect in &effects.known {
            let name = format!("`{}`", writer.text(*effect));
            if !names.contains(&name) {
                names.push(name);
            }
        }
        if names.is_empty() {
            return Some("the code here can have no effects".to_owned());
        }
        Some(format!(
            "the code here can have the effects {}",
            names.join(", ")
        ))
    }

    /// Checks code whose effects have to be among those of `row`.
    pub(crate) fn in_function<T>(
        &mut self,
        row: TyId,
        limit: Limit,
        check: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.in_code_of(None, row, limit, check)
    }

    /// The same for the code of a closure.
    pub(crate) fn in_code_of<T>(
        &mut self,
        closure: Option<ExprId>,
        row: TyId,
        limit: Limit,
        check: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.scopes.push(Scope::Function {
            row,
            limit,
            closure,
        });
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
                operation: self.called_effect(id),
                node: self.node(id),
                call: Some(id),
            });
        }
    }

    /// The effect of the operation that an expression calls, if it calls one.
    fn called_effect(&self, id: ExprId) -> Option<ItemId> {
        if let Expr::Call { function, .. } = self.body.expressions[id].content
            && let Expr::Operation { effect, .. } = self.body.expressions[function].content
        {
            return Some(effect);
        }
        None
    }

    pub(crate) fn pass_on(&mut self, mut new: Performed) {
        if let Some(Scope::Function {
            limit: Limit::Test, ..
        }) = self.scopes.last()
        {
            self.only_failures(&mut new);
        }
        match self.scopes.last_mut() {
            Some(Scope::Handler { performed, .. }) => performed.push(new),
            Some(Scope::Function {
                row,
                limit,
                closure,
            }) => {
                if *limit == Limit::Main {
                    self.found.of_main.push(new.clone());
                }
                if let Some(closure) = *closure {
                    self.found.in_closures.push(InClosure {
                        closure,
                        performed: new.clone(),
                    });
                }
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
                    operation: None,
                    node,
                    call: None,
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
        if let Some(unclear) = included.unclear {
            self.report_unclear(unclear, &need);
            return;
        }
        // One that breaks a bound is reported for it, and adding it to the signature would not help.
        let missing = included.missing.iter().copied();
        let missing: Vec<_> = missing
            .filter(|effect| !self.breaks_bound(*effect))
            .collect();
        self.report_missing_effects(&missing, &need);
        // Once is enough.
        need.performed.caught.extend(included.missing);
        if included.waiting != Waiting::No {
            need.waiting = included.waiting;
            self.needs.push(need);
        }
    }

    /// Compares the effects that had to wait. Adding effects to one function can add them to others,
    /// so this goes on until nothing changes. This runs twice: before the numbers get their types,
    /// so that a number does not decide which effect is meant (EFF-03), and after, which is the
    /// last time.
    pub(crate) fn settle_effects(&mut self, time: When) {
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
            // More effects can be found when the numbers have their types, so it is compared
            // once more then. A type that is not that of a number can also be found only then:
            // `get(7)` gives the type that `i32` chose.
            let variables = self.unifier.variables_in(need.performed.row);
            let mut kinds = variables.iter().map(|ty| self.unifier.kind(*ty));
            let is_open = time == When::Early && kinds.any(|kind| kind == Some(VariableKind::Any));
            if need.waiting != Waiting::ForTypes || is_open {
                self.needs.push(need);
            } else if self.error.is_none() {
                let message = "it is not clear which of the effects of this function is meant";
                self.fail(SpecRule::EFF_03, need.performed.node, message);
            }
        }
    }

    /// Reports two effects of which either one could be a certain effect of the row they go to,
    /// while the other one goes on with its other effects (EFF-07).
    fn report_unclear(&mut self, unclear: Unclear, need: &Need) {
        let performed = &need.performed;
        let writer = self.writer();
        let (first, second) = (writer.text(unclear.first), writer.text(unclear.second));
        let subject = match performed.name {
            Some(name) => format!("`{}`", self.text(name)),
            None => "this function".to_owned(),
        };
        let which = match self.unifier.parameter_in(unclear.target) {
            Some(UsedParameter { name, of }) => {
                format!("decides `{}` of `{}`", self.text(name), self.text(of))
            }
            None => format!("is `{}` here", writer.text(unclear.target)),
        };
        let message = format!(
            "{subject} has the effects `{first}` and `{second}`, and it is not clear which one \
             {which} and which one goes on with the other effects"
        );
        let note = "pass a function that has only one of the two, for example a closure that \
                    catches the other one with `try` or `handle`";
        let place = self.place(performed.node);
        let error = self.report(Report::new(SpecRule::EFF_07, place, message).note(note));
        // What the effects would have decided is not known, which is reported once.
        let error = self.unifier.types.error(error);
        let undecided = self.unifier.variables_in(unclear.target);
        for ty in undecided.into_iter().chain([need.to]) {
            // An error fits every type.
            let _is_possible = self.unifier.unify(ty, error);
        }
    }

    /// What code can do, as the start of a message.
    pub(crate) fn can(&self, effect: TyId, name: Option<Symbol>) -> String {
        let text = self.writer().text(effect);
        let subject = match name {
            Some(name) => format!("`{}`", self.text(name)),
            None => "this".to_owned(),
        };
        match (self.error_of(effect), self.unifier.get(effect)) {
            (Some(error), _) => {
                let error = self.writer().text(error);
                format!("{subject} can fail with `{error}`")
            }
            (None, Ty::Effect(..)) => format!("{subject} can use the effect `{text}`"),
            (None, _) => format!("{subject} can have any effect of `{text}`"),
        }
    }

    /// Reports effects of a test that it has to handle itself (MOD-23).
    fn only_failures(&mut self, performed: &mut Performed) {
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
                call: None,
            });
        }
    }
}
