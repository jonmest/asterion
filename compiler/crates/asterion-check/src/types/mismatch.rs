//! What type code should have, and the messages if it has another one.

use asterion_diag::Report;
use asterion_resolve::{ExprId, Primitive};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::{Mismatch, VariableKind};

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
    ClosureResult,
    /// This type is written for it.
    Annotation(NodeId),
    /// Tests have no result.
    Test,
    /// It is an argument.
    Argument {
        function: Option<Symbol>,
        parameter: Option<Symbol>,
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

impl Checker<'_, '_> {
    /// Checks that a value of the type `found` can be used where `want` is needed.
    pub(crate) fn expect(&mut self, found: TyId, want: Want, node: NodeId) -> TyId {
        // Code that never finishes fits everywhere (TYP-04).
        if !self.unifier.is(found, Primitive::Never)
            && let Err(mismatch) = self.usable(found, want.ty, node)
        {
            let report = self.mismatch(mismatch, found, want, node);
            self.report(report);
        }
        want.ty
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
        self.pass(from, to, node)
    }

    pub(crate) fn mismatch(
        &self,
        mismatch: Mismatch,
        found: TyId,
        want: Want,
        node: NodeId,
    ) -> Report {
        let place = self.place(node);
        let (expected, actual) = self.writer().both(want.ty, found);
        let subject = self.subject(want.because);
        let message = match mismatch {
            Mismatch::Different => format!("{subject} should be `{expected}`, but is `{actual}`"),
            Mismatch::Endless => {
                format!(
                    "{subject} would need a type that contains itself, because `{actual}` would \
                     have to be the same as `{expected}`"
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
        let rule = match want.because {
            _ if are_numbers => SpecRule::TYP_17,
            Because::Condition => SpecRule::EXP_17,
            Because::NoElse => SpecRule::EXP_18,
            Because::Logic | Because::Left(_) => SpecRule::TYP_23,
            Because::Result(_)
            | Because::ClosureResult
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
        };
        let report = self.explain(Report::new(rule, place, message), want);
        if are_numbers {
            return report.note("numbers are never converted on their own");
        }
        match self.advice(want.ty, found) {
            Some(advice) => report.note(advice),
            None => report,
        }
    }

    fn subject(&self, because: Because) -> String {
        match because {
            Because::Argument {
                function,
                parameter: Some(parameter),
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
            | Because::ClosureResult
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
            Because::ClosureResult => report.note("this is the result of the closure"),
            Because::Argument { .. }
            | Because::ClosureParameter
            | Because::Field(_)
            | Because::Condition
            | Because::Answer(_)
            | Because::Position
            | Because::Element(None)
            | Because::Logic => report,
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
