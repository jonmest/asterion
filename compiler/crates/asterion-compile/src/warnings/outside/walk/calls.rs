//! Calls: of the functions of the table, of the functions of the program, and of the others,
//! whose results the walk does not follow (TYP-65).

use asterion_check::Ty;
use asterion_resolve::{Argument, Expr, ExprId, Literal, Primitive};
use asterion_span::{ItemId, Symbol};

use crate::warnings::outside::found::{Asked, Given, Met, Way};
use crate::warnings::outside::possible::{Condition, Known, Limit, Numbers, Operation};
use crate::warnings::outside::table::{Danger, Does, Key};
use crate::warnings::outside::taint::{Root, Size, Step, Taint};
use crate::warnings::outside::walk::follow::{Code, Walk};
use crate::warnings::outside::walk::judge::{At, Needs};

/// A value that a call passes, and the parameter that gets it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Passed {
    pub(crate) parameter: usize,
    pub(crate) value: ExprId,
}

/// A call whose arguments were walked.
pub(super) struct Call<'call> {
    pub(super) id: ExprId,
    item: Option<ItemId>,
    passed: &'call [Passed],
    pub(super) taints: &'call [Taint],
}

impl Call<'_> {
    fn at(&self, parameter: usize) -> Option<usize> {
        self.passed
            .iter()
            .position(|passed| passed.parameter == parameter)
    }

    pub(super) fn taint(&self, parameter: usize) -> Taint {
        let found = self.at(parameter).and_then(|index| self.taints.get(index));
        found.cloned().unwrap_or_default()
    }

    fn value(&self, parameter: usize) -> Option<ExprId> {
        let index = self.at(parameter)?;
        self.passed.get(index).map(|passed| passed.value)
    }
}

/// The values that call `id` passes, by parameter. `receiver` is the value before the dot.
pub(crate) fn passed(
    code: Code<'_>,
    id: ExprId,
    receiver: Option<ExprId>,
    arguments: &[Argument],
) -> Vec<Passed> {
    let first = usize::from(receiver.is_some());
    let positions = code.checked.arguments.get(&id);
    let mut passed: Vec<Passed> = receiver
        .map(|value| Passed {
            parameter: 0,
            value,
        })
        .into_iter()
        .collect();
    for (index, argument) in arguments.iter().enumerate() {
        let found = positions
            .and_then(|positions| positions.get(index))
            .copied();
        passed.push(Passed {
            parameter: found.unwrap_or(index.saturating_add(first)),
            value: argument.value,
        });
    }
    passed
}

impl Walk<'_, '_> {
    /// `f(a, b)`
    pub(super) fn call(&mut self, id: ExprId, function: ExprId, arguments: &[Argument]) -> Taint {
        let passed = passed(self.code, id, None, arguments);
        let content = &self.code.body.expressions[function].content;
        // `Some(value)` is the value.
        if let Expr::Constructor(constructor) = content {
            let mut taint = Taint::default();
            for passed in &passed {
                taint = taint.with(&self.expr(passed.value).whole());
            }
            if !self.is_wrapper(id) {
                return taint;
            }
            let condition = self.created(constructor);
            if condition.yes.is_ended() {
                // What is in an `Err` is none of the numbers of the `Result`.
                taint = taint.with_number(self.values.fixed(Numbers::none()));
            }
            return taint.with_condition(condition);
        }
        if let (Expr::Resume, Some(asked)) = (content, self.clause) {
            let mut taint = Taint::default();
            for passed in &passed {
                taint = taint.with(&self.expr(passed.value).whole());
            }
            self.meet_operation(asked, Way::Out, &taint);
            return Taint::default();
        }
        let (key, item) = if let Expr::Operation { effect, name } = content {
            (Some(Key::Operation(*effect, *name)), None)
        } else {
            let item = self
                .code
                .checked
                .functions
                .get(&function)
                .map(|used| used.item);
            (item.map(|item| Key::Function(item.file, item.name)), item)
        };
        let result = self.called(id, key, item, &passed);
        if let Some(Key::Operation(effect, name)) = key {
            let asked = Asked { effect, name };
            if let Some(source) = self.known.operations.source(asked, Way::Out) {
                return result.with(&self.origins.root(Root::Source(source)));
            }
        }
        result
    }

    /// Notes a value that goes through an operation. One that was compared before is left out: what the
    /// comparison said is not known on the other side.
    pub(super) fn meet_operation(&mut self, asked: Asked, way: Way, value: &Taint) {
        if self.origins.is_compared(value) {
            return;
        }
        for root in self.origins.roots(value) {
            match root {
                Root::Source(source) => self.found.met.push(Met { asked, way, source }),
                Root::Parameter(parameter) if way == Way::In => {
                    self.found.summary.given.push(Given { parameter, asked });
                }
                Root::Parameter(_) => {}
            }
        }
    }

    /// `a.f(b)`
    pub(super) fn method(&mut self, id: ExprId, receiver: ExprId, arguments: &[Argument]) -> Taint {
        let passed = passed(self.code, id, Some(receiver), arguments);
        let item = self.code.checked.functions.get(&id).map(|used| used.item);
        let key = item.map(|item| Key::Function(item.file, item.name));
        self.called(id, key, item, &passed)
    }

    fn called(
        &mut self,
        id: ExprId,
        key: Option<Key>,
        item: Option<ItemId>,
        passed: &[Passed],
    ) -> Taint {
        let known = self.known;
        let rows = key.map_or(&[][..], |key| known.table.find(key));
        let mut taints = Vec::new();
        for value in passed {
            taints.push(self.argument(rows, *value));
        }
        if let Some(Key::Operation(effect, name)) = key {
            for taint in &taints {
                self.meet_operation(Asked { effect, name }, Way::In, taint);
            }
        }
        // A question about a value, such as `text.is_empty()`, looks at it.
        if self.is_bool(id) {
            for taint in &taints {
                self.origins.look(taint);
            }
        }
        let call = Call {
            id,
            item,
            passed,
            taints: &taints,
        };
        let mut result = Taint::default();
        for does in rows {
            result = result.with(&self.does(*does, &call));
        }
        if rows.is_empty()
            && let Some(item) = item
        {
            return self.own(item, &call);
        }
        if !rows.contains(&Does::IsEmpty) {
            self.leave_arguments_in_doubt(&call);
        }
        result
    }

    /// Walks an argument of a function that does this. A closure that gets a value from outside is
    /// walked later.
    fn argument(&mut self, rows: &[Does], passed: Passed) -> Taint {
        let mut sources = rows.iter().filter_map(|does| {
            if let Does::Calls(parameter, source) = *does {
                (parameter == passed.parameter).then_some(source)
            } else {
                None
            }
        });
        let content = &self.code.body.expressions[passed.value].content;
        if let Expr::Closure(_) = content
            && let Some(source) = sources.next()
        {
            let first = self.origins.root(Root::Source(source));
            self.wait(passed.value, first);
            return Taint::default();
        }
        self.expr(passed.value)
    }

    fn does(&mut self, does: Does, call: &Call<'_>) -> Taint {
        match does {
            Does::Least => {
                self.calculated(Operation::Least, [&call.taint(0), &call.taint(1)], call.id)
            }
            Does::Most => {
                self.calculated(Operation::Most, [&call.taint(0), &call.taint(1)], call.id)
            }
            Does::Clamps => {
                let below = [&call.taint(0), &call.taint(2)];
                let below = self.calculated(Operation::Least, below, call.id);
                self.calculated(Operation::Most, [&below, &call.taint(1)], call.id)
            }
            Does::IsEmpty => self.is_empty(call),
            Does::Gives(source) => self.origins.root(Root::Source(source)),
            Does::Keeps(parameter) => call.taint(parameter).whole(),
            Does::Takes(parameter) => match self.step(call, parameter) {
                Some(step) => self.origins.take(&call.taint(parameter), step),
                None => Taint::default(),
            },
            Does::Splits(parameter) => match self.step(call, parameter) {
                Some(step) => self.origins.pieces(&call.taint(parameter), step),
                None => Taint::default(),
            },
            Does::Measures(parameter) => match call.item {
                Some(item) => self.length(&call.taint(parameter), item),
                None => Taint::default(),
            },
            Does::Stops(parameter, danger) | Does::Refuses(parameter, danger) => {
                if let (Some(item), Some(value)) = (call.item, call.value(parameter)) {
                    let name = self.known.program.symbols.text(item.name);
                    // A function of a trait is called without the name of the trait.
                    let (is_of_trait, name) = match name.split_once('.') {
                        Some((_, name)) => (true, name),
                        None => (false, &*name),
                    };
                    let needs = self.needs_of(danger, name, call);
                    if danger == Danger::Fit && !self.can_miss(value, &needs) {
                        return Taint::default();
                    }
                    let start = if is_of_trait { "try" } else { "checked" };
                    let has_safe = matches!(does, Does::Stops(..));
                    let safe = has_safe.then(|| format!("{start}_{name}"));
                    let at = At {
                        operation: call.id,
                        operand: value,
                        danger,
                        needs,
                    };
                    self.sink(&at, &call.taint(parameter), safe.as_deref());
                }
                Taint::default()
            }
            Does::Calls(..) => Taint::default(),
        }
    }

    /// The step from an argument to what the function that is called gives of it.
    fn step(&self, call: &Call<'_>, parameter: usize) -> Option<Step> {
        let text = self.text_argument(call, parameter);
        call.item.map(|item| Step::Call(item, text))
    }

    /// The length of `value`, which the function `item` gives.
    fn length(&mut self, value: &Taint, item: ItemId) -> Taint {
        let mut length = self.origins.measure(value, Step::Call(item, None));
        if let Size::Elements(len) = value.size {
            let len = i128::try_from(len).unwrap_or(i128::MAX);
            length = length.with_number(self.values.fixed(Numbers::one(len)));
        } else if !length.is_clean() {
            length = self.with_number(length, lengths());
        }
        length.size = Size::IsLength;
        length
    }

    /// `items.is_empty()`, which says whether the length is 0.
    fn is_empty(&mut self, call: &Call<'_>) -> Taint {
        let known = self.known;
        let measures = call.item.map(|item| known.table.lengths_beside(item));
        let mut condition = Condition::default();
        for measure in measures.unwrap_or_default() {
            let step = Step::Call(*measure, None);
            let length = self.origins.measure(&call.taint(0), step);
            if length.is_clean() {
                continue;
            }
            let length = self.with_number(length, lengths());
            let number = self.number_of(&length);
            let [empty, others] = [Numbers::one(0), Numbers::all().without(0)];
            let [empty, others] = [empty, others].map(Known::numbers);
            let more = self.known_if(number, &empty, &others);
            condition.yes = condition.yes.and(&more.yes);
            condition.no = condition.no.and(&more.no);
        }
        Taint::condition(condition)
    }

    /// What a parameter of the function `name` needs, so that it does not panic.
    fn needs_of(&self, danger: Danger, name: &str, call: &Call<'_>) -> Needs {
        let len = match call.taint(0).size {
            Size::Elements(len) => Some(len),
            Size::Unknown | Size::IsLength => None,
        };
        let limited = |most, len| Needs::Limited { most, len };
        match danger {
            Danger::Zero => Needs::NotZero,
            Danger::Position => limited(Limit::Below, len),
            Danger::End => limited(Limit::AtMostLength, len),
            Danger::Large => limited(Limit::AtMostLength, None),
            Danger::Empty | Danger::Low | Danger::High => Needs::Comparison,
            Danger::Width => {
                let range = match self.ty(call.id) {
                    Some(Ty::Primitive(primitive)) => primitive.integer_range(),
                    _ => None,
                };
                let bits = range.map(|range| {
                    let count = range.end().saturating_sub(*range.start());
                    i128::from(i128::BITS.saturating_sub(count.leading_zeros()))
                });
                bits.map_or(Needs::Comparison, |bits| {
                    Needs::In(0..=bits.saturating_sub(1))
                })
            }
            Danger::Fit => {
                let to = name.strip_prefix("to_").and_then(Primitive::named);
                let to = to.and_then(Primitive::integer_range);
                to.map_or(Needs::Comparison, Needs::In)
            }
        }
    }

    /// Whether a conversion such as `to_u8` can get a number that does not fit.
    fn can_miss(&self, value: ExprId, needs: &Needs) -> bool {
        let from = match self.ty(value) {
            Some(Ty::Primitive(from)) => from.integer_range(),
            _ => None,
        };
        let (Some(from), Needs::In(to)) = (from, needs) else {
            return true;
        };
        from.start() < to.start() || from.end() > to.end()
    }

    /// The first text written in the code among the other arguments, as `"count"` in
    /// `http.query(request, "count")`, so that two queries are two values.
    pub(super) fn text_argument(&self, call: &Call<'_>, parameter: usize) -> Option<Symbol> {
        let others = call
            .passed
            .iter()
            .filter(|passed| passed.parameter != parameter);
        others.into_iter().find_map(|passed| {
            if let Expr::Literal(Literal::String(text)) =
                self.code.body.expressions[passed.value].content
            {
                Some(text)
            } else {
                None
            }
        })
    }
}

/// The lengths that something from outside can have. More elements hardly fit into the memory, and a
/// warning about each `len().to_i32()` would help nobody.
fn lengths() -> Numbers {
    Numbers::between(0, i128::from(i32::MAX))
}
