//! Calls with a gap, as `f(_, a)`, which are closures (EXP-11), and calls after `|>` that should have
//! one (EXP-10).

use std::mem;

use asterion_diag::{Edge, Edit, Fix, Report};
use asterion_resolve::{
    Argument, Closure, ClosureForm, Expr, ExprId, LocalId, Pattern, PatternId, Statement,
};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::operations::Within;
use crate::code::effects::resume::Resume;
use crate::code::effects::scopes::Scope;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::{Origin, VariableKind};

/// The value of a variable before a closure with a gap. It is checked where the closure uses the
/// variable, because the parameter there says what its type should be, but as code around the
/// closure, where it runs.
pub(crate) struct Held {
    local: LocalId,
    pattern: PatternId,
    value: ExprId,
    outside: Outside,
}

/// How much of what surrounds the code is also around the closure.
#[derive(Clone, Copy)]
struct Outside {
    scopes: usize,
    results: usize,
    visible: usize,
    within: usize,
    resume: Resume,
}

/// What is only around code in the closure.
struct Inside {
    scopes: Vec<Scope>,
    results: Vec<Want>,
    visible: Vec<LocalId>,
    within: Vec<Within>,
    resume: Resume,
}

impl Checker<'_, '_> {
    /// The closure that `f(_, a)` stands for, if `value` is one.
    pub(crate) fn gap_closure(&self, value: ExprId) -> Option<&Closure> {
        let mut content = &self.body.expressions[value].content;
        if let Expr::Block {
            value: Some(value), ..
        } = content
        {
            content = &self.body.expressions[*value].content;
        }
        let Expr::Closure(closure) = content else {
            return None;
        };
        (closure.form == ClosureForm::Gap).then_some(closure)
    }

    /// Checks the closure `value` after `statements`, whose values are worked out before it is made.
    // [EXP-11]
    pub(crate) fn gap(
        &mut self,
        statements: &[Statement],
        value: ExprId,
        want: Option<Want>,
    ) -> TyId {
        let outside = Outside {
            scopes: self.scopes.len(),
            results: self.results.len(),
            visible: self.visible.len(),
            within: self.within.len(),
            resume: self.resume,
        };
        let first = self.held.len();
        for statement in statements {
            if let Statement::Let { pattern, value, .. } = *statement
                && let Some(local) = self.variable_of(pattern)
            {
                self.held.push(Held {
                    local,
                    pattern,
                    value,
                    outside,
                });
            }
        }
        let ty = self.expr(value, want);
        // After a mistake, the code of the closure may not have been checked.
        for held in self.held.split_off(first.min(self.held.len())) {
            self.check_held(&held, None);
        }
        ty
    }

    fn variable_of(&self, pattern: PatternId) -> Option<LocalId> {
        let Pattern::Variable(local, None) = self.body.patterns[pattern].content else {
            return None;
        };
        Some(local)
    }

    /// The value that an argument in a call with a gap stands for, if it is not checked yet, or the
    /// argument itself.
    pub(crate) fn held_value(&self, argument: ExprId) -> ExprId {
        let Expr::Local(local) = self.body.expressions[argument].content else {
            return argument;
        };
        let held = self.held.iter().find(|held| held.local == local);
        held.map_or(argument, |held| held.value)
    }

    /// Checks the value of `local` now if it waits for its first use, which should be `want`.
    pub(crate) fn use_held(&mut self, local: LocalId, want: Option<Want>) {
        let Some(at) = self.held.iter().position(|held| held.local == local) else {
            return;
        };
        let held = self.held.remove(at);
        let inside = self.leave(held.outside);
        self.check_held(&held, want);
        self.enter(inside);
    }

    fn check_held(&mut self, held: &Held, want: Option<Want>) {
        self.lets.push(None);
        let ty = self.expr(held.value, want);
        self.lets.pop();
        self.only_pattern(held.pattern, ty);
    }

    /// Takes away what is only around code in the closure.
    fn leave(&mut self, outside: Outside) -> Inside {
        Inside {
            scopes: rest(&mut self.scopes, outside.scopes),
            results: rest(&mut self.results, outside.results),
            visible: rest(&mut self.visible, outside.visible),
            within: rest(&mut self.within, outside.within),
            resume: mem::replace(&mut self.resume, outside.resume),
        }
    }

    fn enter(&mut self, inside: Inside) {
        self.scopes.extend(inside.scopes);
        self.results.extend(inside.results);
        self.visible.extend(inside.visible);
        self.within.extend(inside.within);
        self.resume = inside.resume;
    }

    /// The name of a variable that the code writes. One for the value of a gap has none.
    pub(crate) fn written_name(&self, local: LocalId) -> Option<Symbol> {
        let name = self.body.locals[local].name;
        (self.text(name) != "_").then_some(name)
    }

    /// The type that a closure called with `arguments` should have, if these are variables, as the one
    /// for the value before `|>` is: their types are those of its parameters.
    // [EXP-10]
    pub(crate) fn wanted_by_arguments(
        &mut self,
        function: ExprId,
        arguments: &[Argument],
    ) -> Option<Want> {
        let body = self.body;
        let Expr::Closure(closure) = &body.expressions[function].content else {
            return None;
        };
        let types = arguments.iter().map(|argument| {
            let Expr::Local(local) = body.expressions[argument.value].content else {
                return None;
            };
            let is_plain = argument.label.is_none() && self.written_name(local).is_none();
            self.found.locals.get(&local).copied().filter(|_| is_plain)
        });
        let parameters: Vec<_> = types.collect::<Option<_>>()?;
        if parameters.is_empty() || parameters.len() != closure.parameters.len() {
            return None;
        }
        let node = self.node(function);
        let result = self
            .unifier
            .variable(VariableKind::Any, Origin::Result, node);
        let row = self
            .unifier
            .variable(VariableKind::Row, Origin::Effects, node);
        let written = closure.parameters.iter().map(|parameter| {
            let annotation = parameter.annotation;
            annotation
                .is_some_and(|annotation| self.quiet_parameter_annotation(annotation).is_local)
        });
        let ty = Ty::Function(Function {
            local: written.collect(),
            parameters: parameters.into(),
            result,
            row,
        });
        Some(Want {
            ty: self.unifier.types.add(ty),
            because: Because::ClosureParameter,
        })
    }

    /// Reports the call `f(y)` in `x |> f(y)` if it does not give a function, or misses an argument:
    /// whoever writes it means `f(_, y)`. Returns whether it is such a call.
    // [EXP-10]
    pub(crate) fn report_piped(&mut self, call: ExprId, given: Option<TyId>) -> Option<TyId> {
        let piped = self.body.piped.iter().find(|piped| piped.call == call)?;
        let (Expr::Call { arguments, .. } | Expr::MethodCall { arguments, .. }) =
            &self.body.expressions[call].content
        else {
            return None;
        };
        let place = self.place(self.node(call));
        let meant = piped.meant.as_deref();
        let shown = meant.unwrap_or("f(_, ...)");
        let why = match given {
            Some(ty) => {
                let ty = self.writer().text(ty);
                format!("after `|>` stands a function, but this call gives `{ty}`")
            }
            None => "`|>` adds no argument to this call".to_owned(),
        };
        let message = format!("{why}; write `{shown}` to pass it the value before `|>`");
        let report = Report::new(SpecRule::EXP_10, place, message);
        let edit = match (arguments.first(), meant) {
            (Some(first), _) => Some(Edit::Insert {
                location: self.place(first.node),
                side: Edge::Before,
                text: "_, ".to_owned(),
            }),
            (None, Some(meant)) => Some(Edit::Replace {
                location: place,
                replacement: meant.to_owned(),
            }),
            (None, None) => None,
        };
        let title = format!("write `{shown}`");
        let report = match edit {
            Some(edit) => report.fix(Fix::new(title, edit)),
            None => report,
        };
        let error = self.report(report);
        Some(self.poison(error))
    }

    /// What a message says about a value at `node` that is a function only because of its gap.
    pub(crate) fn gap_note(&self, node: NodeId) -> Option<&'static str> {
        let mut expressions = self.body.expressions.iter();
        let is_gap = expressions.any(|(id, expression)| {
            expression.node == node
                && matches!(expression.content, Expr::Closure(_))
                && self.gap_closure(id).is_some()
        });
        is_gap.then_some(
            "`_` makes this a function that waits for its argument, and calls nothing yet",
        )
    }
}

/// Takes the elements from `count` on out of `all`.
fn rest<T>(all: &mut Vec<T>, count: usize) -> Vec<T> {
    all.split_off(count.min(all.len()))
}
