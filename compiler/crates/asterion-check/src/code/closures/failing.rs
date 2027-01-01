//! Closures that turn a failure into a value inside of what a call gives (EFF-60).
//!
//! `items.map(save)` stops at the first failure, and `items.map(fn(item) save(item))` would go on and put
//! each failure into the array. Whoever writes the second one mostly means the first.

use asterion_diag::Report;
use asterion_resolve::{
    Argument, Closure, Expr, ExprId, LocalId, Pattern, PatternId, SignatureKind,
};
use asterion_span::ItemId;
use asterion_spec::SpecRule;

use crate::checker;
use crate::checker::Checker;
use crate::types::mismatch::Because;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::written;
use crate::types::written::{Source, Written};

/// Where a failure goes on that a function passes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GoesOn {
    /// The call can fail.
    ThroughCall,
    /// What the call gives can fail later, as a stream does.
    InValue,
}

impl Checker<'_, '_> {
    /// Whether nothing but a type parameter says what a closure gives, and its failure could go on through
    /// the call that gets the closure. This has to be asked before the code of the closure is checked.
    pub(super) fn gives_anything(&self, result: Option<TyId>, row: TyId) -> bool {
        result.is_some_and(|result| self.is_undecided(result))
            && self.unifier.effects(row).rest.is_some()
    }

    /// Reports a closure that gets a value and ends with a call that can fail, without a `?`, if the
    /// function that gets the closure puts the `Result` into something else.
    // [EFF-60]
    pub(super) fn check_kept_failure(&mut self, id: ExprId, closure: &Closure) {
        let call = self.last(closure.value);
        if closure.parameters.is_empty() || !self.found.kept.contains(&call) {
            return;
        }
        let Some(Because::Argument {
            function: Some(function),
            callee: Some(callee),
            position,
            ..
        }) = self.shares.because.get(&id).copied()
        else {
            return;
        };
        let Some(goes_on) = self.puts_into_other(callee, position) else {
            return;
        };
        let (function, inner) = (self.text(function), self.called_text(call));
        let message = format!(
            "`{inner}` can fail, but this code neither passes the failure on nor stops: \
             `{function}` would only get it as a value"
        );
        let report = Report::new(SpecRule::EFF_60, self.place(self.node(call)), message);
        let written = self.with_names(call);
        let is_block = self.has_statements(closure.value);
        let (pass_on, keep) = if is_block {
            (format!("{written}?"), format!("attempt {{ {written}? }}"))
        } else {
            let parameters = closure.parameters.iter();
            let names = parameters.map(|parameter| self.name_of_pattern(parameter.pattern));
            let names = names.collect::<Vec<_>>().join(", ");
            let passed = if self.is_only_passed_on(closure, call) {
                inner
            } else {
                format!("fn({names}) {written}?")
            };
            (
                self.around(id, &function, &passed),
                self.around(
                    id,
                    &function,
                    &format!("fn({names}) attempt {{ {written}? }}"),
                ),
            )
        };
        let pass_on = match goes_on {
            GoesOn::ThroughCall if is_block => {
                format!("`{pass_on}` here, and `?` after the call of `{function}`")
            }
            GoesOn::ThroughCall => format!("`{pass_on}?`"),
            GoesOn::InValue => format!("`{pass_on}`"),
        };
        let report = report.note(format!("to pass the first failure on, write {pass_on}"));
        self.report(report.note(format!("to keep each one as a value, write `{keep}`")));
    }

    /// The call that gets the closure `id`, with `passed` in its place.
    fn around(&self, id: ExprId, function: &str, passed: &str) -> String {
        let is_it = |value: ExprId| value == id || self.last(value) == id;
        let mut expressions = self.body.expressions.iter();
        let found = expressions.find_map(|(call, expression)| {
            let (Expr::Call { arguments, .. } | Expr::MethodCall { arguments, .. }) =
                &expression.content
            else {
                return None;
            };
            let has_it = arguments.iter().any(|argument| is_it(argument.value));
            has_it.then_some((call, arguments))
        });
        let Some((call, arguments)) = found else {
            return format!("{function}({passed})");
        };
        let arguments = arguments.iter().map(|argument| {
            let label = argument.label.map(|label| self.text(label) + ": ");
            let is_closure = is_it(argument.value);
            let value = is_closure.then(|| passed.to_owned());
            label.unwrap_or_default() + &value.unwrap_or_else(|| self.name_or_dots(argument.value))
        });
        let arguments = arguments.collect::<Vec<_>>().join(", ");
        format!("{}({arguments})", self.called_text(call))
    }

    /// Where the failure of a function that is the argument at `position` goes on, if what the callee gives
    /// has the result of that function inside of it or not at all. `None` if it gives that result itself, as
    /// `transaction` does: then the call gives the `Result`, as every call does. `None` also if the result
    /// is no type parameter.
    fn puts_into_other(&self, callee: ItemId, position: usize) -> Option<GoesOn> {
        let signature = (self.context.signatures)(callee)?;
        let SignatureKind::Function(function) = &signature.kind else {
            return None;
        };
        let mut types = Types::default();
        let own = checker::own_parameters(callee, signature, &self.context, &mut types);
        let written = Written::silent(self.context, callee, &mut types, |all| {
            written::function_types(all, function, Source::new(signature, &own))
        });
        let Ty::Function(taken) = types.get(*written.parameters.get(position)?) else {
            return None;
        };
        let is_open = matches!(types.get(taken.result), Ty::Param(_));
        if !is_open || written.result == taken.result {
            return None;
        }
        let of_call: Vec<_> = types.get(written.row).parts().collect();
        let is_shared =
            |effect| of_call.contains(&effect) && matches!(types.get(effect), Ty::Param(_));
        Some(if types.get(taken.row).parts().any(is_shared) {
            GoesOn::ThroughCall
        } else {
            GoesOn::InValue
        })
    }

    /// Whether a closure gives its parameters to a function in their order and does nothing else, so that
    /// the function can stand there itself.
    fn is_only_passed_on(&self, closure: &Closure, call: ExprId) -> bool {
        let Expr::Call { arguments, .. } = &self.body.expressions[call].content else {
            return false;
        };
        let parameters = closure.parameters.iter();
        let parameters = parameters.map(|parameter| self.variable_in(parameter.pattern));
        let given = arguments
            .iter()
            .map(|argument| self.variable_given(argument));
        arguments.len() == closure.parameters.len()
            && parameters
                .zip(given)
                .all(|(own, given)| own.is_some() && own == given)
    }

    fn variable_in(&self, pattern: PatternId) -> Option<LocalId> {
        match self.body.patterns[pattern].content {
            Pattern::Variable(local, None) => Some(local),
            Pattern::Variable(_, Some(_))
            | Pattern::Error(_)
            | Pattern::Wildcard
            | Pattern::Literal(..)
            | Pattern::Constructor { .. }
            | Pattern::Record { .. }
            | Pattern::Tuple(_)
            | Pattern::List { .. }
            | Pattern::Text(_)
            | Pattern::Or(_) => None,
        }
    }

    fn variable_given(&self, argument: &Argument) -> Option<LocalId> {
        let is_plain = argument.label.is_none();
        let Expr::Local(local) = self.body.expressions[argument.value].content else {
            return None;
        };
        is_plain.then_some(local)
    }

    /// Whether a block does something before its last expression.
    fn has_statements(&self, block: ExprId) -> bool {
        let Expr::Block {
            statements,
            value: Some(value),
        } = &self.body.expressions[block].content
        else {
            return false;
        };
        !statements.is_empty() || self.has_statements(*value)
    }

    fn name_of_pattern(&self, pattern: PatternId) -> String {
        let local = self.variable_in(pattern);
        local.map_or_else(|| "...".to_owned(), |local| self.name_or_value(local))
    }

    /// A call with its arguments, as far as they are variables.
    fn with_names(&self, call: ExprId) -> String {
        let (Expr::Call { arguments, .. } | Expr::MethodCall { arguments, .. }) =
            &self.body.expressions[call].content
        else {
            return self.call_text(call);
        };
        let arguments = arguments.iter().map(|argument| {
            let label = argument.label.map(|label| self.text(label) + ": ");
            label.unwrap_or_default() + &self.name_or_dots(argument.value)
        });
        let arguments = arguments.collect::<Vec<_>>().join(", ");
        format!("{}({arguments})", self.called_text(call))
    }

    /// An argument if it is a variable, or else dots.
    fn name_or_dots(&self, argument: ExprId) -> String {
        let Expr::Local(local) = self.body.expressions[argument].content else {
            return "...".to_owned();
        };
        self.name_or_value(local)
    }

    /// The name of a variable, or one for the value of a gap, which has none.
    fn name_or_value(&self, local: LocalId) -> String {
        let name = self.local_text(local);
        if name == "_" {
            "value".to_owned()
        } else if name.contains("...") {
            "...".to_owned()
        } else {
            name
        }
    }
}
