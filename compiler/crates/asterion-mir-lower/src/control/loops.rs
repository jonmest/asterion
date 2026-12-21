//! Finds the loop that `for pattern in items { body }` stands for in Core (EXP-19).
//!
//! Core writes such a loop as steps for `items` and for the `state` that `Iter.start` gives, and
//! a `loop` around a `match` of `Iter.next` on them, whose first arm is `Some((item, next))`. The
//! arm sets `state` to `next` before the body, so that `continue` works. Only that shape, with the
//! `start` and `next` of the implementations of the prelude for `Range` of whole numbers, `Array`,
//! and `List` is lowered without the calls of `Iter` and without the `Option` and the pair that
//! each round makes. Every other loop is lowered as it is written.

use asterion_core::{Arm, Definition, Expr, ExprId, Integer, LoopId, Pattern, PatternId, Step};
use asterion_core::{Program, Ty, Used, VariableId};
use asterion_span::{FileId, ItemId, UnorderedSet};

use crate::code::children;
use crate::code::function::{Lowering, Valued};
use crate::problem::Lowered;

/// What a `for` loop goes through, if it is something that the prelude implements `Iter` for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// A range of whole numbers of this type.
    Range(Integer),
    /// An array.
    Array,
    /// A list.
    List,
    /// A map.
    Map,
    /// A set.
    Set,
}

/// The parts of a `for` loop in Core.
#[derive(Debug, Clone, Copy)]
pub(super) struct ForLoop {
    /// The array, list, or range.
    pub(super) items: ExprId,
    /// What each round gives to the body: a variable or `_`.
    pub(super) item: PatternId,
    /// The body.
    pub(super) round: ExprId,
    /// What `break` and `continue` refer to.
    pub(super) id: LoopId,
    /// What it goes through.
    pub(super) kind: Kind,
}

impl<'core> Lowering<'_, 'core> {
    /// The loop that a `for` over a range of whole numbers, an array, or a list is, lowered without
    /// the calls of `Iter`. `None` for any other steps.
    pub(crate) fn known_loop(&mut self, steps: &[Step], value: ExprId) -> Lowered<Option<Valued>> {
        let Some(found) = self.recognized(steps, value) else {
            return Ok(None);
        };
        match found.kind {
            Kind::Range(integer) => self.counting_loop(&found, integer),
            Kind::Array => self.array_loop(&found),
            Kind::List => self.list_loop(&found),
            Kind::Map | Kind::Set => self.tree_loop(&found, found.kind),
        }
        .map(Some)
    }

    /// Recognizes the code that `for` becomes.
    fn recognized(&self, steps: &[Step], value: ExprId) -> Option<ForLoop> {
        let body = self.body;
        let [kept, started] = steps else {
            return None;
        };
        let Pattern::Variable(items, None) = &body.patterns[kept.pattern] else {
            return None;
        };
        let Pattern::Variable(state, None) = &body.patterns[started.pattern] else {
            return None;
        };
        let start = self.call_on(started.value, &[*items])?;
        let Expr::Loop { id, body: inside } = &body.expressions[value] else {
            return None;
        };
        let Expr::Match { value: asked, arms } = &body.expressions[*inside] else {
            return None;
        };
        let next = self.call_on(*asked, &[*items, *state])?;
        let kind = self.known_kind(start, next)?;
        let [found, others] = &arms[..] else {
            return None;
        };
        let (item, round) = self.found_item(found, *state)?;
        let ends = matches!(body.patterns[others.pattern], Pattern::Any)
            && others.condition.is_none()
            && matches!(&body.expressions[others.value], Expr::Break(ends) if ends == id);
        let free = !children::mentions(body, round, &[*items, *state]);
        (ends && free).then_some(ForLoop {
            items: kept.value,
            item,
            round,
            id: *id,
            kind,
        })
    }

    /// The function of a call whose arguments are exactly these variables.
    fn call_on(&self, call: ExprId, variables: &[VariableId]) -> Option<&'core Used> {
        let body = self.body;
        let Expr::Call {
            used, arguments, ..
        } = &body.expressions[call]
        else {
            return None;
        };
        let is_variable = |(argument, variable): (&ExprId, &VariableId)| matches!(&body.expressions[*argument], Expr::Variable(found) if found == variable);
        let same =
            arguments.len() == variables.len() && arguments.iter().zip(variables).all(is_variable);
        same.then_some(used)
    }

    /// The pattern of the item and the body of the arm
    /// `Some((item, next)) => { state = next; body }`.
    fn found_item(&self, arm: &Arm, state: VariableId) -> Option<(PatternId, ExprId)> {
        let body = self.body;
        let Pattern::Fields { variant, fields } = &body.patterns[arm.pattern] else {
            return None;
        };
        let [field] = &fields[..] else {
            return None;
        };
        let Pattern::Tuple(parts) = &body.patterns[field.pattern] else {
            return None;
        };
        let [item, next] = parts[..] else {
            return None;
        };
        let Pattern::Variable(next, None) = &body.patterns[next] else {
            return None;
        };
        let is_simple = self.always_fits(item);
        let Expr::Block { steps, value } = &body.expressions[arm.value] else {
            return None;
        };
        let [only] = &steps[..] else {
            return None;
        };
        let Expr::Assign {
            variable,
            value: assigned,
        } = &body.expressions[only.value]
        else {
            return None;
        };
        let sets = matches!(&body.expressions[*assigned], Expr::Variable(from) if from == next)
            && *variable == state
            && matches!(body.patterns[only.pattern], Pattern::Any);
        let fits = variant.as_deref() == Some("Some") && arm.condition.is_none();
        (is_simple && sets && fits).then_some((item, *value))
    }

    /// What the items are, if `start` and `next` are those that the prelude has for `Range` of whole
    /// numbers, `Array`, or `List`.
    fn known_kind(&self, start: &Used, next: &Used) -> Option<Kind> {
        let known = &self.context.iterations;
        let is = |pair: &Option<Pair>| {
            pair.is_some_and(|pair| pair.start == start.function && pair.next == next.function)
        };
        if is(&known.array) {
            return Some(Kind::Array);
        }
        if is(&known.list) {
            return Some(Kind::List);
        }
        if is(&known.map) {
            return Some(Kind::Map);
        }
        if is(&known.set) {
            return Some(Kind::Set);
        }
        let types = (&start.types[..], &next.types[..]);
        let (&[Ty::Integer(integer)], &[Ty::Integer(same)]) = types else {
            return None;
        };
        (is(&known.range) && integer == same).then_some(Kind::Range(integer))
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

/// Whether a range includes its upper end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RangeEnd {
    /// `a..b`, without the upper end.
    Excluded,
    /// `a..=b`, with the upper end.
    Included,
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
    map: Option<Pair>,
    set: Option<Pair>,
    range_without_end: Option<ItemId>,
    range_with_end: Option<ItemId>,
    pub(crate) array_enumerate: Option<ItemId>,
    pub(crate) array_zip: Option<ItemId>,
}

impl Iterations {
    /// Which range constructor a function is, if it is one of the prelude's.
    pub(super) fn range_end(&self, function: ItemId) -> Option<RangeEnd> {
        if self.range_without_end == Some(function) {
            Some(RangeEnd::Excluded)
        } else if self.range_with_end == Some(function) {
            Some(RangeEnd::Included)
        } else {
            None
        }
    }
}

/// The function of the prelude with this name, if it is there.
fn prelude_function(core: &Program, prelude: FileId, name: &str) -> Option<ItemId> {
    let found = core
        .functions
        .iter()
        .find(|found| found.name == name && found.id.file == prelude);
    found.map(|found| found.id)
}

/// The functions of the implementations of `Iter` for `Range`, `Array`, and `List` that are in the
/// same file as `Option`, which is the prelude: a type of the program with the same name is not it.
/// Implementations that nothing uses are not in the program, but their functions are, as the calls
/// name them.
pub(crate) fn find_iterations(core: &Program, standard: &UnorderedSet<FileId>) -> Iterations {
    let option = core.declared.types.iter().find(|declaration| {
        declaration.name == "Option"
            && matches!(&declaration.definition, Definition::Sum(variants)
                if variants.first().is_some_and(|variant| variant.name == "Some"))
    });
    let Some(option) = option else {
        return Iterations::default();
    };
    let prelude = option.id.file;
    let find = |name: &str, standard_only: Option<&UnorderedSet<FileId>>| {
        let member = |function: &str| {
            let wanted = format!("impl Iter for {name}.{function}");
            let found = core.functions.iter().find(|found| {
                found.name == wanted
                    && match standard_only {
                        Some(files) => files.contains(&found.id.file),
                        None => found.id.file == prelude,
                    }
            });
            found.map(|found| found.id)
        };
        Some(Pair {
            start: member("start")?,
            next: member("next")?,
        })
    };
    let is_array = |id: &ItemId, count: usize| {
        let declared = core
            .declared
            .functions
            .iter()
            .find(|declared| declared.id == *id);
        declared.is_some_and(|declared| {
            declared.parameters.len() == count
                && declared
                    .parameters
                    .iter()
                    .all(|ty| matches!(ty, Ty::Array(_)))
        })
    };
    let array_function = |name: &str, count: usize| {
        let found = core.functions.iter().find(|function| {
            function.name == name
                && standard.contains(&function.id.file)
                && is_array(&function.id, count)
        });
        found.map(|found| found.id)
    };
    Iterations {
        range: find("Range[T]", None),
        array: find("Array[T]", None),
        list: find("List[T]", None),
        map: find("Map[K,V]", Some(standard)),
        set: find("Set[T]", Some(standard)),
        range_without_end: prelude_function(core, prelude, "range"),
        range_with_end: prelude_function(core, prelude, "range_with_end"),
        array_enumerate: array_function("enumerate", 1),
        array_zip: array_function("zip", 2),
    }
}
