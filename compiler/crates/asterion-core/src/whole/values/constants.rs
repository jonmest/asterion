//! The functions without parameters that are calculated once as values outside of functions (EFF-06).

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::in_place;
use crate::traits::Used;
use crate::tree::{Body, Effects, Expr, ExprId, Function, Literal, Program};
use crate::ty::Ty;
use crate::whole::values::cells::Cells;

/// The most words of objects and text that a function may make to be calculated once as a value.
const MOST_WORDS: usize = 65_536;

impl Program {
    /// Makes each function without parameters that gives the same value every time, cannot panic,
    /// and makes a small value a value outside functions, so that it is calculated once (EFF-06).
    #[must_use]
    pub fn with_constant_functions(mut self) -> Self {
        let promoted = constant_functions(&self);
        if promoted.is_empty() {
            return self;
        }
        let set = set_of(&promoted);
        for function in &mut self.functions {
            rewrite_body(&mut function.body, &set);
        }
        for test in &mut self.tests {
            rewrite_body(&mut test.body, &set);
        }
        let mut present = set_of(&self.values);
        for id in promoted {
            if present.insert(id) {
                self.values.push(id);
            }
        }
        self
    }
}

/// The items of a list, as a set.
fn set_of(ids: &[ItemId]) -> UnorderedSet<ItemId> {
    let mut set = UnorderedSet::default();
    for id in ids {
        set.insert(*id);
    }
    set
}

/// The functions that can be calculated once as values, in the order of their declarations.
fn constant_functions(program: &Program) -> Vec<ItemId> {
    let analysis = Analysis::new(program);
    let (total, costs) = analysis.total();
    let mut used_as_value = UnorderedSet::default();
    let mut called = UnorderedSet::default();
    for function in &program.functions {
        scan_uses(&function.body, &mut used_as_value, &mut called);
    }
    for test in &program.tests {
        scan_uses(&test.body, &mut used_as_value, &mut called);
    }
    let mut promoted = Vec::new();
    for id in &analysis.order {
        let Some(function) = analysis.functions.get(id).copied() else {
            continue;
        };
        let small = costs
            .get(id)
            .copied()
            .unwrap_or(MOST_WORDS.saturating_add(1))
            <= MOST_WORDS;
        if total.contains(id)
            && function.body.parameters.is_empty()
            && !used_as_value.contains(id)
            && called.contains(id)
            && small
        {
            promoted.push(*id);
        }
    }
    promoted
}

/// What says whether the functions of a program are pure, cannot panic, end, and are small.
struct Analysis<'program> {
    /// The functions by their item, for their code.
    functions: UnorderedMap<ItemId, &'program Function>,
    /// The functions in the order of the program.
    order: Vec<ItemId>,
    /// The functions that are pure and have no type parameters, evidence, or type that can hold a cell.
    eligible: UnorderedSet<ItemId>,
    /// The values outside functions that are already there.
    values: UnorderedSet<ItemId>,
    /// The values outside functions whose type cannot hold a cell.
    plain_values: UnorderedSet<ItemId>,
    /// The types whose values can hold a cell.
    cells: Cells<'program>,
}

impl<'program> Analysis<'program> {
    fn new(program: &'program Program) -> Self {
        let excluded = excluded(program);
        let values = set_of(&program.values);
        let cells = Cells::of(program);
        let mut results: UnorderedMap<ItemId, &Ty> = UnorderedMap::default();
        for signature in &program.declared.functions {
            results.insert(signature.id, &signature.result);
        }
        let mut functions = UnorderedMap::default();
        let mut order = Vec::new();
        let mut eligible = UnorderedSet::default();
        for function in &program.functions {
            functions.insert(function.id, function);
            order.push(function.id);
            let plain_result = results
                .get(&function.id)
                .is_some_and(|result| !cells.holds(result));
            let plain_variables = function
                .body
                .variables
                .iter()
                .all(|(_, variable)| !cells.holds(&variable.ty));
            let is_eligible = !excluded.contains(&function.id)
                && !values.contains(&function.id)
                && function.type_parameters.is_empty()
                && function.outer == 0
                && function.needs.is_empty()
                && function.fixed.is_empty()
                && function.body.effects.is_pure()
                && plain_result
                && plain_variables;
            if is_eligible {
                eligible.insert(function.id);
            }
        }
        let mut plain_values = UnorderedSet::default();
        for value in &program.values {
            let plain = results
                .get(value)
                .is_some_and(|result| !cells.holds(result));
            if plain {
                plain_values.insert(*value);
            }
        }
        Self {
            functions,
            order,
            eligible,
            values,
            plain_values,
            cells,
        }
    }

    /// Whether a value of this type cannot hold a cell whose contents can change.
    fn ty_plain(&self, ty: &Ty) -> bool {
        !self.cells.holds(ty)
    }

    /// The functions that are safe for every argument, and the words that each one makes.
    fn total(&self) -> (UnorderedSet<ItemId>, UnorderedMap<ItemId, usize>) {
        let mut scans: UnorderedMap<ItemId, Vec<ItemId>> = UnorderedMap::default();
        for id in &self.order {
            let Some(function) = self.functions.get(id).copied() else {
                continue;
            };
            if self.eligible.contains(id)
                && let Some(calls) = self.scan_body(&function.body)
            {
                scans.insert(*id, calls);
            }
        }
        let (mut pending, dependents) = self.waiting(&scans);
        let mut ready: Vec<ItemId> = self
            .order
            .iter()
            .copied()
            .filter(|id| pending.get(id).copied() == Some(0))
            .collect();
        let mut total = UnorderedSet::default();
        let mut costs = UnorderedMap::default();
        while let Some(id) = ready.pop() {
            if total.contains(&id) {
                continue;
            }
            let Some(function) = self.functions.get(&id).copied() else {
                continue;
            };
            let cost = cost_of(&function.body, &costs);
            costs.insert(id, cost);
            total.insert(id);
            Self::finish(&id, &dependents, &mut pending, &mut ready);
        }
        (total, costs)
    }

    /// How many calls each function waits for, and which functions wait for each callee.
    fn waiting(
        &self,
        scans: &UnorderedMap<ItemId, Vec<ItemId>>,
    ) -> (
        UnorderedMap<ItemId, usize>,
        UnorderedMap<ItemId, Vec<ItemId>>,
    ) {
        let mut pending = UnorderedMap::default();
        let mut dependents: UnorderedMap<ItemId, Vec<ItemId>> = UnorderedMap::default();
        for id in &self.order {
            let Some(calls) = scans.get(id) else {
                continue;
            };
            pending.insert(*id, calls.len());
            for callee in calls {
                dependents.or_default(*callee).push(*id);
            }
        }
        (pending, dependents)
    }

    /// Says that one callee ended, and lets its callers begin when none is left.
    fn finish(
        id: &ItemId,
        dependents: &UnorderedMap<ItemId, Vec<ItemId>>,
        pending: &mut UnorderedMap<ItemId, usize>,
        ready: &mut Vec<ItemId>,
    ) {
        let Some(callers) = dependents.get(id) else {
            return;
        };
        for caller in callers {
            let Some(count) = pending.get(caller).copied() else {
                continue;
            };
            let left = count.saturating_sub(1);
            pending.insert(*caller, left);
            if left == 0 {
                ready.push(*caller);
            }
        }
    }

    /// The functions that this body calls, if every expression in it is pure, cannot panic, and ends.
    fn scan_body(&self, body: &Body) -> Option<Vec<ItemId>> {
        let mut calls = Calls::default();
        let mut left = vec![body.value];
        while let Some(id) = left.pop() {
            let expression = &body.expressions[id];
            if !self.safe_expression(expression, &mut calls) {
                return None;
            }
            let children = in_place::children(expression);
            left.extend(children.into_iter().map(|child| child.expr));
        }
        Some(calls.list)
    }

    /// Whether one expression is pure, cannot panic, and ends, adding its calls.
    fn safe_expression(&self, expression: &Expr, calls: &mut Calls) -> bool {
        match expression {
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Block { .. }
            | Expr::Match { .. }
            | Expr::Tuple(_)
            | Expr::Field { .. }
            | Expr::Not(_) => true,
            Expr::Create { ty, .. }
            | Expr::Array { ty, .. }
            | Expr::List { ty, .. }
            | Expr::Wrap { ty, .. }
            | Expr::Compare { ty, .. }
            | Expr::Text { ty, .. } => self.ty_plain(ty),
            Expr::Value(value) => self.values.contains(value) && self.plain_values.contains(value),
            Expr::Call { used, effects, .. } => self.safe_call(used, effects, calls),
            Expr::Function(_)
            | Expr::Apply { .. }
            | Expr::Closure { .. }
            | Expr::Element { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::BuiltIn { .. }
            | Expr::Join(_)
            | Expr::Perform { .. }
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Defer { .. }
            | Expr::Try { .. }
            | Expr::Assign { .. }
            | Expr::Loop { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Return(_)
            | Expr::Panic(_) => false,
        }
    }

    /// Whether a call goes directly to another eligible function without effects or handlers.
    fn safe_call(&self, used: &Used, effects: &Effects, calls: &mut Calls) -> bool {
        let safe = used.member.is_none()
            && used.types.is_empty()
            && used.evidence.is_empty()
            && effects.row.is_pure()
            && effects.handlers.is_empty()
            && self.eligible.contains(&used.function);
        if safe && calls.seen.insert(used.function) {
            calls.list.push(used.function);
        }
        safe
    }
}

/// The functions that a body calls, each once, in the order in which they are found.
#[derive(Default)]
struct Calls {
    /// The functions, in the order in which they are found.
    list: Vec<ItemId>,
    /// The functions that are in `list`.
    seen: UnorderedSet<ItemId>,
}

/// The functions that may not become a value outside functions: the start, foreign code, and the
/// members of traits and implementations.
fn excluded(program: &Program) -> UnorderedSet<ItemId> {
    let mut excluded = UnorderedSet::default();
    if let Some(main) = &program.main {
        excluded.insert(main.function);
    }
    for foreign in &program.foreign {
        excluded.insert(foreign.id);
    }
    for described in &program.traits {
        for function in &described.functions {
            excluded.insert(function.id);
        }
    }
    for implementation in &program.implementations {
        for member in &implementation.functions {
            excluded.insert(member.wanted);
            excluded.insert(member.used.function);
        }
    }
    excluded
}

/// Says which functions are called directly and which ones are used as a function value.
fn scan_uses(
    body: &Body,
    used_as_value: &mut UnorderedSet<ItemId>,
    called: &mut UnorderedSet<ItemId>,
) {
    for (_, expression) in body.expressions.iter() {
        match expression {
            Expr::Function(used) => {
                used_as_value.insert(used.function);
            }
            Expr::Call { used, .. } if used.member.is_none() => {
                called.insert(used.function);
            }
            _ => {}
        }
    }
}

/// The words that one evaluation of a body makes, through the functions it calls.
fn cost_of(body: &Body, costs: &UnorderedMap<ItemId, usize>) -> usize {
    let mut total = 0_usize;
    let mut left: Vec<ExprId> = vec![body.value];
    while let Some(id) = left.pop() {
        let expression = &body.expressions[id];
        total = total.saturating_add(words_of(expression));
        if let Expr::Call { used, .. } = expression {
            let callee = costs
                .get(&used.function)
                .copied()
                .unwrap_or(MOST_WORDS.saturating_add(1));
            total = total.saturating_add(callee);
        }
        if total > MOST_WORDS {
            return MOST_WORDS.saturating_add(1);
        }
        let children = in_place::children(expression);
        left.extend(children.into_iter().map(|child| child.expr));
    }
    total
}

/// The words that an expression makes, not counting the expressions inside it.
fn words_of(expression: &Expr) -> usize {
    match expression {
        Expr::Literal(Literal::String(text)) => text.len(),
        Expr::Create { fields, .. } => 4_usize.saturating_add(fields.len()),
        Expr::Tuple(parts) => 4_usize.saturating_add(parts.len()),
        Expr::Array { elements, .. } => 4_usize.saturating_add(elements.len()),
        Expr::List { elements, .. } => elements.len().saturating_mul(5).saturating_add(4),
        Expr::Text { .. } => 64,
        _ => 0,
    }
}

/// Replaces every direct call to a promoted function with the value outside functions.
fn rewrite_body(body: &mut Body, promoted: &UnorderedSet<ItemId>) {
    let mut replaced = Vec::new();
    for (id, expression) in body.expressions.iter() {
        let Expr::Call { used, effects, .. } = expression else {
            continue;
        };
        let replace = promoted.contains(&used.function)
            && used.member.is_none()
            && effects.row.is_pure()
            && effects.handlers.is_empty();
        if replace {
            replaced.push((id, used.function));
        }
    }
    for (id, function) in replaced {
        body.expressions[id] = Expr::Value(function);
    }
}
