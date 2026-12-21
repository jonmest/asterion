//! The loops that `for` becomes in Core over a range, an array, or a list (EXP-19).
//!
//! Core writes a `for` loop as two steps for the items and the state of `Iter`, around a loop of a
//! match of `Iter.next`. This file finds that shape when `start` and `next` are those of the
//! prelude's own `Range`, `Array`, and `List` implementations, so that the JavaScript target can
//! emit a counting or walking loop instead of calling `Iter`. Every other loop keeps the general
//! path.

use asterion_core::{
    Arm, Definition, Expr, ExprId, Integer, LoopId, Pattern, PatternId, Program, Step, Ty, Used,
    VariableId,
};
use asterion_span::ItemId;

use crate::code::children;
use crate::code::statements::Code;

/// What a `for` loop goes through, if it is something that the prelude implements `Iter` for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A range of whole numbers of this type.
    Range(Integer),
    /// An array.
    Array,
    /// A list.
    List,
}

/// The parts of a `for` loop in Core.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ForLoop {
    /// The step that keeps the items in a variable.
    pub(crate) kept: Step,
    /// That variable.
    pub(crate) items: VariableId,
    /// What each round gives to the body: a variable or `_`.
    pub(crate) item: PatternId,
    /// The body.
    pub(crate) round: ExprId,
    /// What `break` and `continue` refer to.
    pub(crate) id: LoopId,
    /// What it goes through.
    pub(crate) kind: Kind,
}

impl Code<'_> {
    /// The loop that a `for` over a range of whole numbers, an array, or a list is. `None` for any
    /// other steps.
    pub(crate) fn known_loop(&self, steps: &[Step], value: ExprId) -> Option<ForLoop> {
        let [kept, started] = steps else {
            return None;
        };
        let Pattern::Variable(items, None) = &self.body.patterns[kept.pattern] else {
            return None;
        };
        let Pattern::Variable(state, None) = &self.body.patterns[started.pattern] else {
            return None;
        };
        let start = self.call_on(started.value, &[*items])?;
        let Expr::Loop { id, body: inside } = &self.body.expressions[value] else {
            return None;
        };
        let Expr::Match { value: asked, arms } = &self.body.expressions[*inside] else {
            return None;
        };
        let next = self.call_on(*asked, &[*items, *state])?;
        let kind = self.shared.iterations.known(start, next)?;
        let [found, others] = &**arms else {
            return None;
        };
        let (item, round) = self.found_item(found, *state)?;
        let ends = matches!(self.body.patterns[others.pattern], Pattern::Any)
            && others.condition.is_none()
            && matches!(&self.body.expressions[others.value], Expr::Break(ends) if ends == id);
        let free = !children::mentions(self.body, round, &[*items, *state]);
        (ends && free).then_some(ForLoop {
            kept: *kept,
            items: *items,
            item,
            round,
            id: *id,
            kind,
        })
    }

    /// The function of a call whose arguments are exactly these variables.
    fn call_on(&self, call: ExprId, variables: &[VariableId]) -> Option<&Used> {
        let Expr::Call {
            used, arguments, ..
        } = &self.body.expressions[call]
        else {
            return None;
        };
        let is_variable = |(argument, variable): (&ExprId, &VariableId)| matches!(&self.body.expressions[*argument], Expr::Variable(found) if found == variable);
        let same =
            arguments.len() == variables.len() && arguments.iter().zip(variables).all(is_variable);
        same.then_some(used)
    }

    /// The pattern of the item and the body of the arm
    /// `Some((item, next)) => { state = next; body }`.
    fn found_item(&self, arm: &Arm, state: VariableId) -> Option<(PatternId, ExprId)> {
        let Pattern::Fields { variant, fields } = &self.body.patterns[arm.pattern] else {
            return None;
        };
        let [field] = &**fields else {
            return None;
        };
        let Pattern::Tuple(parts) = &self.body.patterns[field.pattern] else {
            return None;
        };
        let [item, next] = &**parts else {
            return None;
        };
        let Pattern::Variable(next, None) = &self.body.patterns[*next] else {
            return None;
        };
        let is_simple = self.always_fits(*item);
        let Expr::Block { steps, value } = &self.body.expressions[arm.value] else {
            return None;
        };
        let [only] = &**steps else {
            return None;
        };
        let Expr::Assign {
            variable,
            value: assigned,
        } = &self.body.expressions[only.value]
        else {
            return None;
        };
        let sets = matches!(&self.body.expressions[*assigned], Expr::Variable(from) if from == next)
            && *variable == state
            && matches!(self.body.patterns[only.pattern], Pattern::Any);
        let fits = variant.as_deref() == Some("Some") && arm.condition.is_none();
        (is_simple && sets && fits).then_some((*item, *value))
    }

    /// Whether a pattern fits every value of its type, so that the loop never ends because it does
    /// not fit.
    fn always_fits(&self, pattern: PatternId) -> bool {
        match &self.body.patterns[pattern] {
            Pattern::Any | Pattern::Variable(_, None) => true,
            Pattern::Tuple(parts) => parts.iter().all(|part| self.always_fits(*part)),
            Pattern::Variable(_, Some(_))
            | Pattern::Literal(_)
            | Pattern::Array { .. }
            | Pattern::Fields { .. }
            | Pattern::Wrapped(_)
            | Pattern::Or(_) => false,
        }
    }
}

/// The functions `start` and `next` of an implementation of `Iter`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pair {
    start: ItemId,
    next: ItemId,
}

/// The implementations of `Iter` in the prelude that loops know.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Iterations {
    range: Option<Pair>,
    array: Option<Pair>,
    list: Option<Pair>,
}

impl Iterations {
    /// What the items are, if `start` and `next` are those that the prelude has for `Range` of
    /// whole numbers, `Array`, or `List`.
    pub(crate) fn known(&self, start: &Used, next: &Used) -> Option<Kind> {
        let is = |pair: &Option<Pair>| {
            pair.is_some_and(|pair| pair.start == start.function && pair.next == next.function)
        };
        if is(&self.array) {
            return Some(Kind::Array);
        }
        if is(&self.list) {
            return Some(Kind::List);
        }
        let start_types: &[Ty] = &start.types;
        let next_types: &[Ty] = &next.types;
        let (&[Ty::Integer(integer)], &[Ty::Integer(same)]) = (start_types, next_types) else {
            return None;
        };
        (is(&self.range) && integer == same).then_some(Kind::Range(integer))
    }
}

/// The functions of the implementations of `Iter` for `Range`, `Array`, and `List` that are in the
/// same file as `Option`, which is the prelude: a type of the program with the same name is not it.
/// Implementations that nothing uses are not in the program, but their functions are, as the calls
/// name them.
pub(crate) fn find_iterations(core: &Program) -> Iterations {
    let option = core.declared.types.iter().find(|declaration| {
        declaration.name == "Option"
            && matches!(&declaration.definition, Definition::Sum(variants)
                if variants.first().is_some_and(|variant| variant.name == "Some"))
    });
    let Some(option) = option else {
        return Iterations::default();
    };
    let find = |name: &str| {
        let member = |function: &str| {
            let wanted = format!("impl Iter for {name}.{function}");
            let found = core
                .functions
                .iter()
                .find(|found| found.name == wanted && found.id.file == option.id.file);
            found.map(|found| found.id)
        };
        Some(Pair {
            start: member("start")?,
            next: member("next")?,
        })
    };
    Iterations {
        range: find("Range[T]"),
        array: find("Array[T]"),
        list: find("List[T]"),
    }
}
