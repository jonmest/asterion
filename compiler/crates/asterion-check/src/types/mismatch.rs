//! What type code should have, and the messages if it has another one.

use asterion_diag::{ErrorReported, Report};
use asterion_resolve::{ClosureForm, Expr, ExprId, Pattern, Primitive};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::{Mismatch, Origin, Unknown, Variable, VariableId, VariableKind};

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
    /// It is what `resume` gives to this operation.
    Answer(Symbol),
    /// It is the result of a `handle`.
    Handled,
    /// It is the code of a `defer`.
    Deferred,
    /// It is the block of a loop.
    Loop,
    /// It is the block of a `for` loop, or what it goes through.
    For,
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
        let open = self.open_number(found);
        // Code that never finishes fits everywhere (TYP-04).
        if !self.unifier.is(found, Primitive::Never)
            && let Err(mismatch) = self.usable(found, want.ty, node)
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
    fn where_fixed(&self, report: Report, found: TyId, node: NodeId) -> Report {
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
        let subject = match found_here.map(|(_, expr)| &expr.content) {
            Some(Expr::Local(local)) => format!("`{}`", self.text(self.body.locals[*local].name)),
            Some(_) | None => "this number".to_owned(),
        };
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
    fn closure_parameter_at(&self, node: NodeId) -> Option<Symbol> {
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

    /// Reports a type that could not be found out (TYP-41).
    pub(crate) fn unknown_type(&mut self, unknown: &Unknown) -> ErrorReported {
        let parameter = self.closure_parameter_at(unknown.node);
        let (what, note) = match (unknown.origin, parameter) {
            (Origin::Parameter, Some(name)) => {
                let name = self.text(name);
                let what = format!("the type of `{name}` is not known here");
                let place = self.place(unknown.node);
                let note = format!("write it after the parameter, as in `fn({name}: i32)`");
                return self.report(Report::new(SpecRule::TYP_41, place, what).note(note));
            }
            (Origin::Parameter, None) => (
                "the type of this parameter is not known here".to_owned(),
                "write it down, as in `fn(x: i32) ...`",
            ),
            (Origin::Generic { name, of }, _) => (
                format!(
                    "the code does not say what the type `{}` of `{}` is here",
                    self.text(name),
                    self.text(of)
                ),
                "write the whole type down, as in `let x: Option[i32] = ...`",
            ),
            (
                Origin::Literal
                | Origin::Result
                | Origin::Element
                | Origin::Effects
                | Origin::Hole
                | Origin::OnlyInEffects { .. },
                _,
            ) => (
                "the type of this is not known here".to_owned(),
                "write it down, as in `let x: i32 = ...`",
            ),
        };
        let place = self.place(unknown.node);
        self.report(Report::new(SpecRule::TYP_41, place, what).note(note))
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
            | Because::Answer(_)
            | Because::Handled
            | Because::Deferred
            | Because::Loop
            | Because::For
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
                let message = "the types here are too large to compare";
                return Report::new(SpecRule::ARC_20, place, message);
            }
            Mismatch::Unclear => {
                let message = format!(
                    "{subject} is `{actual}`, and it is not clear which of its effects is which \
                     one in `{expected}`"
                );
                return Report::new(SpecRule::EFF_03, place, message);
            }
        };
        let are_numbers = self.is_number(want.ty) && self.is_number(found);
        let rule = if are_numbers {
            SpecRule::TYP_17
        } else {
            rule(want.because)
        };
        let report = self.explain(Report::new(rule, place, message), want);
        let report = match shown {
            Some(shown) => shown.add_to(report),
            None => report,
        };
        if are_numbers {
            let report = self.where_fixed(report, found, node);
            return self.number_advice(report, found, want.ty);
        }
        if let Some(advice) = self.text_advice(found, want.ty) {
            return report.note(advice);
        }
        match self.advice(want.ty, found) {
            Some(advice) => report.note(advice),
            None => report,
        }
    }

    /// Says that numbers are not converted on their own, and which function converts.
    fn number_advice(&self, report: Report, found: TyId, want: TyId) -> Report {
        let report = report.note("numbers are never converted on their own");
        match self.conversion_advice(found, want) {
            Some(advice) => report.note(advice),
            None => report,
        }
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
            | Because::Deferred
            | Because::Loop
            | Because::For
            | Because::Assigned(_)
            | Because::Handled => "this".to_owned(),
        }
    }

    fn explain(&self, report: Report, want: Want) -> Report {
        match want.because {
            Because::Result(node) => report.label(self.place(node), "the type of the result"),
            Because::Annotation(node) => report.label(self.place(node), "because of this type"),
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
            Because::Rest => report.note("`..` adds the elements of a list"),
            Because::Left(id) | Because::Assigned(id) => {
                let ty = self.writer().text(want.ty);
                report.label(self.place(self.node(id)), format!("this is `{ty}`"))
            }
            Because::NoElse => report.note("an `if` without `else` has no value"),
            Because::Test => report.note("a test has no result"),
            Because::Handled => report.note("this is the result of the whole `handle`"),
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
            Because::Condition | Because::Logic => {
                report.note("write a comparison, as in `value == 1`")
            }
            Because::Argument { .. }
            | Because::ClosureParameter
            | Because::Field(_)
            | Because::Answer(_)
            | Because::Position
            | Because::Element(None) => report,
        }
    }

    /// What was probably meant.
    fn advice(&self, want: TyId, found: TyId) -> Option<String> {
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

    fn is_number(&self, ty: TyId) -> bool {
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
        Because::Logic | Because::Left(_) => SpecRule::TYP_23,
        Because::Result(_)
        | Because::ClosureResult(_)
        | Because::ClosureParameter
        | Because::Annotation(_)
        | Because::Test
        | Because::Argument { .. }
        | Because::Field(_)
        | Because::Element(_)
        | Because::Rest
        | Because::Handled
        | Because::Branch(_) => SpecRule::TYP_15,
        Because::Position => SpecRule::EXP_42,
        Because::Answer(_) => SpecRule::EFF_12,
        Because::Deferred => SpecRule::EXP_32,
        Because::Loop => SpecRule::EXP_20,
        Because::For => SpecRule::EXP_19,
        Because::Assigned(_) => SpecRule::EXP_07,
    }
}
