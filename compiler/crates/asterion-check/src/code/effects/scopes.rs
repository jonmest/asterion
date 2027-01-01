//! What code can do besides having a result (sections 2 and 3 of the effects chapter).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{Expr, ExprId};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::operations::Handled;
use crate::code::effects::sources::InClosure;
use crate::found::TypeAt;
use crate::types::rows::{Inclusion, Unclear, UsedParameter, Waiting, When};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Mismatch, VariableKind};

/// What happens to the effects of some code.
pub(crate) enum Scope {
    /// They have to be among the effects of a function.
    Function {
        row: TyId,
        limit: Limit,
        /// The closure whose code it is, if it is one.
        closure: Option<ExprId>,
        /// Where the effects of shared variables go, if the effects of the closure are written: a
        /// program cannot write these (EFF-59).
        shared: Option<TyId>,
    },
    /// `handle` catches some, and the others go on.
    Handler {
        performed: Vec<Performed>,
        handled: Vec<Handled>,
        /// Whether this is the code of a `defer`, which catches nothing but cannot be stopped
        /// (EXP-36).
        is_deferred: bool,
        /// Whether this is a clause that answers. A failure in it goes to whoever called the operation, and to nobody
        /// further out (EFF-12).
        is_clause: bool,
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
    /// The closure whose code it is, if it is one.
    pub(crate) closure: Option<ExprId>,
    /// Which of the effects have to be there.
    pub(crate) which: Which,
    pub(crate) waiting: Waiting,
}

/// Which effects of some code matter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Which {
    All,
    /// Those that a program can write.
    Written,
    /// Those of shared variables (EFF-59).
    Shared,
}

/// The effects that code in one place can have.
#[derive(Debug, Default)]
pub(crate) struct Allowed {
    /// Those that `handle` around it catches.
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

    /// A sentence for the message of `todo()` (PRG-77). `None` if the effects are not known.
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
        self.in_scope(
            Scope::Function {
                row,
                limit,
                closure: None,
                shared: None,
            },
            check,
        )
    }

    /// The same for code whose effects go to `scope`.
    pub(crate) fn in_scope<T>(&mut self, scope: Scope, check: impl FnOnce(&mut Self) -> T) -> T {
        self.scopes.push(scope);
        let result = check(self);
        self.scopes.pop();
        result
    }

    /// Adds the effects of a call to those of the code around it (EFF-03, EFF-06).
    pub(crate) fn perform(&mut self, id: ExprId, row: TyId, name: Option<Symbol>) {
        self.perform_at(self.node(id), id, row, name);
    }

    /// `perform` for a call that messages show at `node`, and not at all of the expression.
    pub(crate) fn perform_at(&mut self, node: NodeId, id: ExprId, row: TyId, name: Option<Symbol>) {
        self.perform_all(
            id,
            Performed {
                row,
                caught: Vec::new(),
                name,
                operation: self.called_effect(id),
                node,
                call: Some(id),
            },
        );
    }

    /// Adds the effects of the call `id` to those of the code around it, without those that are
    /// caught.
    pub(crate) fn perform_all(&mut self, id: ExprId, performed: Performed) {
        let effects = self.unifier.effects(performed.row);
        if !effects.known.is_empty() || effects.rest.is_some() {
            let ty = performed.row;
            self.found.effects.push(TypeAt { id, ty });
            self.pass_on(performed);
        }
    }

    /// The effect of the operation that an expression calls, if it calls one.
    pub(crate) fn called_effect(&self, id: ExprId) -> Option<ItemId> {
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
        if let Some(Scope::Function {
            limit: Limit::Guard,
            ..
        }) = self.scopes.last()
        {
            self.pass_on_from_guard(new.clone());
        }
        match self.scopes.last_mut() {
            Some(Scope::Handler { performed, .. }) => performed.push(new),
            Some(Scope::Function {
                row,
                limit,
                closure,
                shared,
            }) => {
                let own = Need {
                    to: *row,
                    limit: *limit,
                    closure: *closure,
                    which: if shared.is_some() {
                        Which::Written
                    } else {
                        Which::All
                    },
                    performed: new.clone(),
                    waiting: Waiting::No,
                };
                let of_shared = shared.map(|to| Need {
                    to,
                    limit: *limit,
                    closure: *closure,
                    which: Which::Shared,
                    performed: new.clone(),
                    waiting: Waiting::No,
                });
                if *limit == Limit::Main {
                    self.found.of_main.push(new.clone());
                }
                if let Some(closure) = *closure {
                    self.found.in_closures.push(InClosure {
                        closure,
                        performed: new.clone(),
                    });
                }
                self.include(own, When::Early);
                if let Some(need) = of_shared {
                    self.include(need, When::Early);
                }
            }
            None => {}
        }
    }

    /// Passes on what the condition of an arm shares to the code around it. It cannot have other
    /// effects, and what it does wrong is reported there.
    fn pass_on_from_guard(&mut self, mut performed: Performed) {
        let Some(guard) = self.scopes.pop() else {
            return;
        };
        let known = self.unifier.effects(performed.row).known.into_iter();
        let others = known.filter(|effect| !matches!(self.unifier.get(*effect), Ty::Shared(_)));
        performed.caught.extend(others);
        self.pass_on(performed);
        self.scopes.push(guard);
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
                closure: None,
                which: Which::All,
                waiting: included.waiting,
            });
        }
        Ok(())
    }

    pub(crate) fn include(&mut self, mut need: Need, when: When) {
        let mut except = need.performed.caught.clone();
        except.extend(self.left_out(&need));
        let inclusion = Inclusion {
            from: need.performed.row,
            except: &except,
            to: need.to,
            when,
        };
        let Ok(included) = self.unifier.include(inclusion) else {
            let message = "this code has too many effects to compare; split it into smaller \
                           functions";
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
                let message = "this function has several effects of the same kind, so write which \
                               one is meant";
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
            "{subject} has the effects `{first}` and `{second}`, and only one of them {which}, but \
             the code does not say which one"
        );
        let note = if self.unifier.like(unclear.target).is_some() {
            "it can fail in too many ways: turn one failure into another with `map_err`, or handle \
             one of them"
        } else if self.error_of(unclear.target).is_some() {
            "write the type of the result of this call, with the failure that it has, or pass a \
             function that has only one of the two"
        } else {
            "pass a function that has only one of the two"
        };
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
            (None, Ty::Shared(variable)) => {
                format!("{subject} changes `{}`", self.local_text(*variable))
            }
            (None, Ty::Effect(..)) => format!("{subject} can use the effect `{text}`"),
            (None, _) => format!("{subject} can have any effect of `{text}`"),
        }
    }
}
