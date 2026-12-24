//! Calls: of the functions of the table, of the functions of the program, and of the others,
//! whose results the walk does not follow (TYP-65).

use asterion_check::Ty;
use asterion_resolve::{Argument, Expr, ExprId, Literal, Primitive};
use asterion_span::{ItemId, Symbol};

use crate::warnings::outside::found::Through;
use crate::warnings::outside::operators::At;
use crate::warnings::outside::table::{Danger, Does, Key};
use crate::warnings::outside::taint::{Root, Step, Taint};
use crate::warnings::outside::walk::{Code, Walk};

/// A value that a call passes, and the parameter that gets it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Passed {
    pub(crate) parameter: usize,
    pub(crate) value: ExprId,
}

/// A call whose arguments were walked.
struct Call<'call> {
    id: ExprId,
    item: Option<ItemId>,
    passed: &'call [Passed],
    taints: &'call [Taint],
}

impl Call<'_> {
    fn at(&self, parameter: usize) -> Option<usize> {
        self.passed
            .iter()
            .position(|passed| passed.parameter == parameter)
    }

    fn taint(&self, parameter: usize) -> Taint {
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
    pub(crate) fn call(&mut self, id: ExprId, function: ExprId, arguments: &[Argument]) -> Taint {
        let passed = passed(self.code, id, None, arguments);
        let content = &self.code.body.expressions[function].content;
        // `Some(value)` is the value.
        if let Expr::Constructor(_) = content {
            let mut taint = Taint::default();
            for passed in &passed {
                taint = taint.with(&self.expr(passed.value).whole());
            }
            return taint;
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
        self.called(id, key, item, &passed)
    }

    /// `a.f(b)`
    pub(crate) fn method(&mut self, id: ExprId, receiver: ExprId, arguments: &[Argument]) -> Taint {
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
            let calls = rows.iter().find_map(|does| match *does {
                Does::Calls(parameter, source) if parameter == value.parameter => Some(source),
                Does::Calls(..)
                | Does::Gives(_)
                | Does::Keeps(_)
                | Does::Takes(_)
                | Does::Measures(_)
                | Does::Splits(_)
                | Does::Stops(..)
                | Does::Refuses(..) => None,
            });
            let is_closure = matches!(
                self.code.body.expressions[value.value].content,
                Expr::Closure(_)
            );
            if let Some(source) = calls
                && is_closure
            {
                let first = self.origins.root(Root::Source(source));
                self.wait(value.value, first);
                taints.push(Taint::default());
            } else {
                taints.push(self.expr(value.value));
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
            result = result.with(&self.own(item, &call));
        }
        result
    }

    fn does(&mut self, does: Does, call: &Call<'_>) -> Taint {
        match does {
            Does::Gives(source) => self.origins.root(Root::Source(source)),
            Does::Keeps(parameter) => call.taint(parameter).whole(),
            Does::Takes(parameter) => {
                let Some(item) = call.item else {
                    return Taint::default();
                };
                let step = Step::Call(item, self.text_argument(call, parameter));
                self.origins.take(&call.taint(parameter), step)
            }
            Does::Splits(parameter) => {
                let Some(item) = call.item else {
                    return Taint::default();
                };
                let step = Step::Call(item, self.text_argument(call, parameter));
                self.origins.pieces(&call.taint(parameter), step)
            }
            Does::Measures(parameter) => {
                let Some(item) = call.item else {
                    return Taint::default();
                };
                self.origins
                    .measure(&call.taint(parameter), Step::Call(item, None))
            }
            Does::Stops(parameter, danger) | Does::Refuses(parameter, danger) => {
                if let (Some(item), Some(value)) = (call.item, call.value(parameter)) {
                    let name = self.known.program.symbols.text(item.name);
                    // A function of a trait is called without the name of the trait.
                    let (is_of_trait, name) = match name.split_once('.') {
                        Some((_, name)) => (true, name),
                        None => (false, &*name),
                    };
                    if danger == Danger::Fit && !self.can_miss(value, name) {
                        return Taint::default();
                    }
                    let start = if is_of_trait { "try" } else { "checked" };
                    let has_safe = matches!(does, Does::Stops(..));
                    let safe = has_safe.then(|| format!("{start}_{name}"));
                    let at = At {
                        operation: call.id,
                        operand: value,
                    };
                    self.sink(at, &call.taint(parameter), danger, safe.as_deref());
                }
                Taint::default()
            }
            Does::Calls(..) => Taint::default(),
        }
    }

    /// Whether a conversion such as `to_u8` can get a number that does not fit.
    fn can_miss(&self, value: ExprId, name: &str) -> bool {
        let to = name.strip_prefix("to_").and_then(Primitive::named);
        let to = to.and_then(Primitive::integer_range);
        let from = match self.ty(value) {
            Some(Ty::Primitive(from)) => from.integer_range(),
            _ => None,
        };
        let (Some(from), Some(to)) = (from, to) else {
            return true;
        };
        from.start() < to.start() || from.end() > to.end()
    }

    /// A call of a function of the program, with what its summary says.
    fn own(&mut self, item: ItemId, call: &Call<'_>) -> Taint {
        let known = self.known;
        let Some(summary) = known.summaries.get(&item) else {
            return Taint::default();
        };
        for reach in &summary.reaches {
            let roots = self.origins.unchecked(&call.taint(reach.parameter));
            if roots.is_empty() {
                continue;
            }
            let through = reach.through.unwrap_or(Through {
                callee: item,
                caller: self.code.item,
            });
            self.reached(&roots, &reach.sink, Some(through));
        }
        let mut result = Taint::default();
        for parameter in &summary.returns {
            let step = Step::Call(item, self.text_argument(call, *parameter));
            let part = self.origins.take(&call.taint(*parameter), step);
            result = result.with(&part);
        }
        if let Some(source) = summary.gives {
            result = result.with(&self.origins.root(Root::Source(source)));
        }
        result
    }

    /// The first text written in the code among the other arguments, as `"count"` in
    /// `http.query(request, "count")`, so that two queries are two values.
    fn text_argument(&self, call: &Call<'_>, parameter: usize) -> Option<Symbol> {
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
