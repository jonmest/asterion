//! What type code should have, and the messages if it has another one.

use asterion_diag::Report;
use asterion_resolve::{ClosureForm, Expr, ExprId, Pattern, Primitive};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::{Mismatch, Origin, Variable, VariableId, VariableKind};

/// The type that code should have.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Want {
    pub(crate) ty: TyId,
    pub(crate) because: Because,
}

/// Why code should have a type.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Because {
    /// It is the result of a function, whose type is written at this place.
    Result(NodeId),
    /// It is the result of a closure, as far as the code around the closure says.
    ClosureResult(ClosureForm),
    /// This type is written for it.
    Annotation(NodeId),
    /// Tests have no result.
    Test,
    /// It is an argument.
    Argument {
        function: Option<Symbol>,
        parameter: Option<Symbol>,
        /// The declared function, whose parameter at `position` has the type.
        callee: Option<ItemId>,
        position: usize,
    },
    /// It is a parameter of a closure, as far as the code around the closure says.
    ClosureParameter,
    /// It is the value of a field.
    Field(Symbol),
    /// It is a condition.
    Condition,
    /// It is an operand of `&&`, `||`, or `!`.
    Logic,
    /// Another branch or arm before it has this type.
    Branch(ExprId),
    /// The left operand has this type.
    Left(ExprId),
    /// It is an element of a list. If nothing around the list says its type, the first element
    /// does.
    Element(Option<ExprId>),
    /// It is the position of an element in an array.
    Position,
    /// It is the rest of a list.
    Rest,
    /// It belongs to an `if` without `else`.
    NoElse,
    /// It is a branch of a statement, which has no value (EXP-45).
    Statement,
    /// It is what `resume` gives to this operation.
    Answer(Symbol),
    /// It is the result of a `handle`.
    Handled,
    /// It is the value of a `stop`, which is that of this `handle`.
    Stopped(NodeId),
    /// It is the code of a `defer`.
    Deferred,
    /// It is the block of a loop.
    Loop,
    /// It is the block of a `for` loop, or what it goes through.
    For,
    /// It is what a `for` loop goes through, and this type is written for each value.
    Item(NodeId),
    /// It is the new value of this variable, or of a part of it.
    Assigned(ExprId),
}

/// Where the type of a number without a suffix was decided, by the code that needed a type (TYP-17).
#[derive(Debug, Clone, Copy)]
pub(crate) struct FixedNumber {
    /// The type of the number, before it was decided.
    variable: VariableId,
    node: NodeId,
    because: Because,
}

impl Checker<'_, '_> {
    /// Checks that a value of the type `found` can be used where `want` is needed.
    pub(crate) fn expect(&mut self, found: TyId, want: Want, node: NodeId) -> TyId {
        self.expect_by(found, want, node, |checker| {
            checker.usable(found, want.ty, node)
        })
    }

    /// The same for a value that nothing can change on its way, as the values that a loop goes
    /// through: a function has to have the same effects.
    pub(crate) fn expect_same(&mut self, found: TyId, want: Want, node: NodeId) -> TyId {
        self.expect_by(found, want, node, |checker| {
            checker.unifier.unify(want.ty, found)
        })
    }

    fn expect_by(
        &mut self,
        found: TyId,
        want: Want,
        node: NodeId,
        fit: impl FnOnce(&mut Self) -> Result<(), Mismatch>,
    ) -> TyId {
        let open = self.open_number(found);
        // Code that never finishes fits everywhere (TYP-04).
        if !self.unifier.is(found, Primitive::Never)
            && let Err(mismatch) = fit(self)
        {
            let report = self.mismatch(mismatch, found, want, node);
            self.report(report);
        } else if let Some(variable) = open
            && self.unifier.kind(found).is_none()
        {
            let because = want.because;
            let fixed = FixedNumber {
                variable,
                node,
                because,
            };
            self.found.numbers.push(fixed);
        }
        want.ty
    }

    /// The type of a number without a suffix whose type is not decided yet.
    fn open_number(&self, ty: TyId) -> Option<VariableId> {
        let kind = self.unifier.kind(ty)?;
        let Ty::Variable(variable) = *self.unifier.get(ty) else {
            return None;
        };
        matches!(kind, VariableKind::Integer | VariableKind::Float).then_some(variable)
    }

    /// Says where the type of a number was decided, if other code did that (TYP-17).
    pub(super) fn where_fixed(&self, report: Report, found: TyId, node: NodeId) -> Report {
        let mut chain = Vec::new();
        let mut ty = found;
        while let Ty::Variable(variable) = *self.unifier.types.get(ty) {
            chain.push(variable);
            let Some(binding) = self.unifier.variables[variable].binding else {
                break;
            };
            ty = binding;
        }
        let mut numbers = self.found.numbers.iter();
        let Some(fixed) = numbers.find(|fixed| chain.contains(&fixed.variable)) else {
            return report;
        };
        let mut expressions = self.body.expressions.iter();
        let found_here = expressions.find(|(_, expr)| expr.node == node);
        let name = match found_here.map(|(_, expr)| &expr.content) {
            Some(Expr::Local(local)) => self.written_name(*local),
            Some(_) | None => None,
        };
        let subject = name.map(|name| format!("`{}`", self.text(name)));
        let subject = subject.unwrap_or_else(|| "this number".to_owned());
        let ty = self.writer().text(found);
        let reason = self.reason(fixed.because);
        let message = format!("{subject} is `{ty}` because {reason}");
        report.label(self.place(fixed.node), message)
    }

    /// Makes two types equal. A function may have fewer effects than the type that is needed
    /// (EFF-09), and it may leave alone an argument that it would be allowed to keep (MODE-17).
    fn usable(&mut self, found: TyId, want: TyId, node: NodeId) -> Result<(), Mismatch> {
        let functions = (self.unifier.get(found), self.unifier.get(want));
        let (Ty::Function(function), Ty::Function(wanted)) = functions else {
            return self.unifier.unify(want, found);
        };
        let (from, to) = (function.row, wanted.row);
        let mut modes = function.local.iter().zip(&wanted.local);
        let keeps_less = modes.all(|(own, wanted)| *own || !*wanted);
        let local = if keeps_less && function.local.len() == wanted.local.len() {
            wanted.local.clone()
        } else {
            function.local.clone()
        };
        let same_effects = Function {
            row: to,
            local,
            ..function.clone()
        };
        let same_effects = self.unifier.types.add(Ty::Function(same_effects));
        self.unifier.unify(want, same_effects)?;
        // A closure that waits for the types of its parameters may have them now, and then its
        // effects are known (TYP-41).
        self.check_decided_closures();
        self.pass(from, to, node)
    }

    /// The place and name of the parameter of a closure whose type is the unknown type `ty`.
    pub(crate) fn closure_parameter_of(&self, ty: TyId) -> Option<(NodeId, Symbol)> {
        let Ty::Variable(id) = *self.unifier.get(ty) else {
            return None;
        };
        let Variable { origin, node, .. } = self.unifier.variables[id];
        let name = self.closure_parameter_at(node)?;
        (origin == Origin::Parameter).then_some((node, name))
    }

    /// The name of the parameter of a closure at `node`, if it is one.
    pub(super) fn closure_parameter_at(&self, node: NodeId) -> Option<Symbol> {
        let closures = self.body.expressions.iter().filter_map(|(_, expr)| {
            let Expr::Closure(closure) = &expr.content else {
                return None;
            };
            Some(closure.parameters.iter())
        });
        let mut patterns = closures.flatten().map(|parameter| parameter.pattern);
        let pattern = patterns.find(|pattern| self.body.patterns[*pattern].node == node)?;
        let Pattern::Variable(local, _) = self.body.patterns[pattern].content else {
            return None;
        };
        Some(self.body.locals[local].name)
    }

    /// Why the type of a number was decided where it was.
    fn reason(&self, because: Because) -> String {
        match because {
            Because::Argument {
                function: Some(function),
                parameter: Some(parameter),
                ..
            } => {
                let (function, parameter) = (self.text(function), self.text(parameter));
                format!("it is passed here as `{parameter}` of `{function}`")
            }
            Because::Position => "it is used here as a position".to_owned(),
            Because::Argument { .. }
            | Because::Result(_)
            | Because::ClosureResult(_)
            | Because::Annotation(_)
            | Because::Test
            | Because::ClosureParameter
            | Because::Field(_)
            | Because::Condition
            | Because::Logic
            | Because::Branch(_)
            | Because::Left(_)
            | Because::Element(_)
            | Because::Rest
            | Because::NoElse
            | Because::Statement
            | Because::Answer(_)
            | Because::Handled
            | Because::Stopped(_)
            | Because::Deferred
            | Because::Loop
            | Because::For
            | Because::Item(_)
            | Because::Assigned(_) => "of this".to_owned(),
        }
    }

    pub(crate) fn mismatch(
        &mut self,
        mismatch: Mismatch,
        found: TyId,
        want: Want,
        node: NodeId,
    ) -> Report {
        if mismatch == Mismatch::Different
            && let Some(report) = self.shares_too_much(found, want, node)
        {
            return report;
        }
        let place = self.place(node);
        let (expected, actual) = self.writer().both(want.ty, found);
        let subject = self.subject(want.because);
        let alias = self.written_alias(want).filter(|alias| *alias != expected);
        let written = match &alias {
            Some(alias) => format!("`{alias}` (which is `{expected}`)"),
            None => format!("`{expected}`"),
        };
        let shown = match mismatch {
            Mismatch::Different => self.difference(found, want, &subject, alias),
            Mismatch::Endless | Mismatch::TooLarge | Mismatch::Unclear => None,
        };
        let message = match mismatch {
            Mismatch::Different => match &shown {
                Some(shown) => shown.message.clone(),
                None => format!("{subject} should be {written}, but is `{actual}`"),
            },
            Mismatch::Endless => {
                format!(
                    "{subject} would need a type that contains itself, because `{actual}` would \
                     have to be the same as {written}"
                )
            }
            Mismatch::TooLarge => {
                let message = "the types here are too large to compare; write a type of your own \
                               for a part of them";
                return Report::new(SpecRule::ARC_20, place, message);
            }
            Mismatch::Unclear => {
                let message = format!(
                    "{subject} should be `{expected}`, but is `{actual}`, which has the same \
                     effect several times"
                );
                return self.unclear(Report::new(SpecRule::EFF_03, place, message), found, want);
            }
        };
        let are_numbers = self.is_number(want.ty) && self.is_number(found);
        let rule = if are_numbers {
            SpecRule::TYP_17
        } else {
            rule(want.because)
        };
        let report = self.explain(Report::new(rule, place, message), found, want);
        let report = match shown {
            Some(shown) => shown.add_to(report),
            None => report,
        };
        self.with_repair(report, found, want, node)
    }

    /// Adds to the report about a type that does not fit what to write at `node` instead.
    fn with_repair(&mut self, report: Report, found: TyId, want: Want, node: NodeId) -> Report {
        if let Because::ClosureResult(ClosureForm::Gap) = want.because {
            return report;
        }
        if let (Ty::Function(_), Some(note)) = (self.unifier.get(found), self.gap_note(node)) {
            return report.note(note);
        }
        if let Some(report) = self.with_field_for_text(&report, want.ty, node) {
            return report;
        }
        // What follows is for the code at `node`, and not for each value of it.
        if let Because::Item(_) = want.because {
            return self.advice_for_items(report, found, want.ty, node);
        }
        let are_numbers = self.is_number(want.ty) && self.is_number(found);
        let repair = self.repair(want.ty, found, node);
        let report = repair.into_iter().fold(report, Report::fix);
        if are_numbers {
            let report = self.where_fixed(report, found, node);
            return self.number_advice(report, found, want.ty, node);
        }
        let advice = self.advice(want, found, node);
        advice.into_iter().fold(report, Report::note)
    }

    pub(crate) fn subject(&self, because: Because) -> String {
        match because {
            Because::Argument {
                function,
                parameter: Some(parameter),
                ..
            } => match function {
                Some(function) => {
                    let (function, parameter) = (self.text(function), self.text(parameter));
                    format!("`{parameter}` of `{function}`")
                }
                None => format!("`{}`", self.text(parameter)),
            },
            Because::Argument { .. } => "this argument".to_owned(),
            Because::Field(name) => format!("the field `{}`", self.text(name)),
            Because::Condition => "the condition".to_owned(),
            Because::ClosureParameter => "this parameter".to_owned(),
            Because::Answer(name) => format!("the answer of `{}`", self.text(name)),
            Because::Element(_) => "this element".to_owned(),
            Because::Item(_) => "each value of this".to_owned(),
            Because::Position => "the position".to_owned(),
            Because::Result(_)
            | Because::ClosureResult(_)
            | Because::Annotation(_)
            | Because::Test
            | Because::Logic
            | Because::Branch(_)
            | Because::Left(_)
            | Because::Rest
            | Because::NoElse
            | Because::Statement
            | Because::Deferred
            | Because::Loop
            | Because::For
            | Because::Assigned(_)
            | Because::Handled
            | Because::Stopped(_) => "this".to_owned(),
        }
    }

    fn explain(&self, report: Report, found: TyId, want: Want) -> Report {
        match want.because {
            // Only `main` can leave out the type of its result (PRG-78).
            Because::Result(NodeId::ROOT) => report.note(
                "`main` has no result unless its type says so, as in `fn main() -> ExitCode`",
            ),
            Because::Result(node) => report.label(self.place(node), "the type of the result"),
            Because::Annotation(node) | Because::Item(node) => {
                report.label(self.place(node), "because of this type")
            }
            Because::Branch(id) => {
                let ty = self.writer().text(want.ty);
                let message = format!("this is `{ty}`, and all results need the same type");
                report.label(self.place(self.node(id)), message)
            }
            Because::Element(Some(id)) => {
                let ty = self.writer().text(want.ty);
                let message = format!("this is `{ty}`, and all elements need the same type");
                report.label(self.place(self.node(id)), message)
            }
            Because::Rest => report.note(
                "`..` works only with a `List`; for an array, write `items.push(item)` or \
                 `items.concat(others)`",
            ),
            Because::Left(id) | Because::Assigned(id) => {
                let ty = self.writer().text(want.ty);
                let report = report.label(self.place(self.node(id)), format!("this is `{ty}`"));
                let is_compared = matches!(want.because, Because::Left(_));
                let advice = self.advice_for_wrapped(want.ty).filter(|_| is_compared);
                advice.into_iter().fold(report, Report::note)
            }
            Because::NoElse => report.note("an `if` without `else` has no value"),
            Because::Statement => {
                report.note("the value of this branch is not used, so it has to be `()`")
            }
            Because::Test => report.note("a test has no result"),
            Because::Handled => report.note("this is the result of the whole `handle`"),
            Because::Stopped(handle) => report.label(
                self.place(handle),
                "`stop` ends this `handle`, and this is its value",
            ),
            Because::Deferred => report.note("the code of a `defer` has no value"),
            Because::Loop | Because::For => report.note("the block of a loop has no value"),
            Because::ClosureResult(ClosureForm::Fn) => {
                report.note("this is the result of the closure")
            }
            Because::ClosureResult(ClosureForm::BlockAfterCall) => {
                report.note("this is the value of the block after the call")
            }
            Because::ClosureResult(ClosureForm::With) => {
                report.note("this is the value of the code after `with`")
            }
            Because::ClosureResult(ClosureForm::Gap) => report.note(
                "`_` makes a function with the result of this call; to change that result, write a \
                 closure, as in `fn(value) f(value, 1)?`",
            ),
            Because::Condition | Because::Logic => report.note(self.advice_for_condition(found)),
            Because::Argument { .. }
            | Because::ClosureParameter
            | Because::Field(_)
            | Because::Answer(_)
            | Because::Position
            | Because::Element(None) => report,
        }
    }

    pub(crate) fn is_number(&self, ty: TyId) -> bool {
        match self.unifier.kind(ty) {
            Some(kind) => matches!(kind, VariableKind::Integer | VariableKind::Float),
            None => {
                matches!(self.unifier.get(ty), Ty::Primitive(primitive) if primitive.is_number())
            }
        }
    }
}

/// The rule that a type that does not fit breaks, by why it should have another type.
fn rule(because: Because) -> SpecRule {
    match because {
        Because::Condition => SpecRule::EXP_17,
        Because::NoElse => SpecRule::EXP_18,
        Because::Statement => SpecRule::EXP_45,
        Because::Logic | Because::Left(_) => SpecRule::TYP_23,
        Because::Result(_)
        | Because::ClosureResult(_)
        | Because::ClosureParameter
        | Because::Annotation(_)
        | Because::Item(_)
        | Because::Test
        | Because::Argument { .. }
        | Because::Field(_)
        | Because::Element(_)
        | Because::Rest
        | Because::Handled
        | Because::Stopped(_)
        | Because::Branch(_) => SpecRule::TYP_15,
        Because::Position => SpecRule::EXP_42,
        Because::Answer(_) => SpecRule::EFF_12,
        Because::Deferred => SpecRule::EXP_32,
        Because::Loop => SpecRule::EXP_20,
        Because::For => SpecRule::EXP_19,
        Because::Assigned(_) => SpecRule::EXP_07,
    }
}
