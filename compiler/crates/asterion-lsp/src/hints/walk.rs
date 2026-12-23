//! Finds the places where a program can panic, and makes a hint for each.

use asterion_compile::{
    Argument, BinaryOperator, Checked, Code, Compilation, Expr, ExprId, Library, Literal, Ty,
};
use asterion_span::{Anchor, FileId, ItemId, TextRange, UnorderedSet};
use serde_json::{Value, json};

use crate::hints::record::{Fix, Hint, Operand, Wrap};
use crate::hints::{scan, table, warned};
use crate::reply;
use crate::text::{self, Encoding};

/// The part of a parent expression before or after an operand.
#[derive(Clone, Copy)]
struct Bounds {
    start: usize,
    end: usize,
}

/// The walk over one file of checked code.
struct Walk<'view> {
    compilation: &'view Compilation,
    library: &'view Library,
    source: &'view str,
    found: Vec<Hint>,
    /// The expressions that are the place of an assignment, which `get` cannot replace.
    assigned: UnorderedSet<ExprId>,
}

/// The hints for `file` as editor diagnostics, in the order of the code. A hint inside the place
/// of a warning about a value from outside is left out, because the warning says more (TYP-65).
pub(crate) fn of(
    compilation: &Compilation,
    library: &Library,
    file: FileId,
    encoding: Encoding,
) -> Vec<Value> {
    let source = compilation.files[file].text();
    let warned = warned::of(compilation, file);
    let hints = list(compilation, library, file);
    let shown = hints
        .iter()
        .filter(|hint| warned::covering(&warned, hint.range).is_none());
    let diagnostics = shown.map(|hint| diagnostic(source, hint, encoding));
    diagnostics.collect()
}

/// The hints for `file`, with the data that their fixes need.
/// There are none in a test file, where stopping is what a wrong value should do.
pub(crate) fn list(compilation: &Compilation, library: &Library, file: FileId) -> Vec<Hint> {
    if compilation.is_test_file(file) {
        return Vec::new();
    }
    let source = compilation.files[file].text();
    let mut walk = Walk {
        compilation,
        library,
        source,
        found: Vec::new(),
        assigned: UnorderedSet::default(),
    };
    walk.file(file);
    let mut found = walk.found;
    found.sort_by_key(|hint| (hint.range.start(), hint.range.end(), hint.message));
    found
}

impl Walk<'_> {
    /// Visits the declarations of `file` that are not tests.
    fn file(&mut self, file: FileId) {
        let compilation = self.compilation;
        let codes = compilation.code(file);
        for code in &codes {
            if !code.test {
                self.body(code);
            }
        }
    }

    /// Visits every expression of a declaration.
    fn body(&mut self, code: &Code<'_>) {
        self.assigned = assigned_places(code);
        for (id, located) in code.body.expressions.iter() {
            let content = &located.content;
            if let Expr::Binary {
                operator,
                left,
                right,
            } = content
            {
                self.binary(code, id, *operator, [*left, *right]);
            } else if let Expr::Index { value, position } = content {
                self.index(code, id, *value, *position);
            } else if let Expr::Call { function, .. } = content {
                self.call(code, id, *function);
            } else if let Expr::MethodCall { receiver, .. } = content {
                self.method(code, id, *receiver);
            }
        }
    }

    /// Checks a binary operator, if it is a division or remainder of whole numbers.
    fn binary(
        &mut self,
        code: &Code<'_>,
        id: ExprId,
        operator: BinaryOperator,
        sides: [ExprId; 2],
    ) {
        let [left, right] = sides;
        if !matches!(operator, BinaryOperator::Divide | BinaryOperator::Remainder) {
            return;
        }
        if !is_whole_number(code.checked, left) || !is_whole_number(code.checked, right) {
            return;
        }
        let right_expression = &code.body.expressions[right].content;
        if matches!(
            right_expression,
            Expr::Literal(Literal::Integer { value, .. }) if *value != 0
        ) {
            return;
        }
        let Some((range, fix)) = self.binary_fix(code, id, operator, sides) else {
            return;
        };
        let message = if operator == BinaryOperator::Divide {
            "can stop the program when the divisor is 0; `checked_div` gives `None`"
        } else {
            "can stop the program when the divisor is 0; `checked_rem` gives `None`"
        };
        self.found.push(Hint {
            range,
            message,
            fix,
        });
    }

    /// The place of a binary operator, and its fix if the operands can be found.
    fn binary_fix(
        &self,
        code: &Code<'_>,
        id: ExprId,
        operator: BinaryOperator,
        [left, right]: [ExprId; 2],
    ) -> Option<(TextRange, Option<Fix>)> {
        let range = self.operator_range(code, left, right, operator)?;
        let parent = self.span(code, id);
        let left_span = self.span(code, left);
        let right_span = self.span(code, right);
        let fix =
            parent
                .zip(left_span)
                .zip(right_span)
                .and_then(|((parent, left_span), right_span)| {
                    let left_bounds = Bounds {
                        start: usize::from(parent.start()),
                        end: usize::from(range.start()),
                    };
                    let right_bounds = Bounds {
                        start: usize::from(range.end()),
                        end: usize::from(parent.end()),
                    };
                    let left = self.operand(code, left, left_span, left_bounds)?;
                    let right = self.operand(code, right, right_span, right_bounds)?;
                    Some(Fix::Binary {
                        range: parent,
                        name: safe_name(operator),
                        left,
                        right,
                    })
                });
        Some((range, fix))
    }

    /// An operand of a binary expression, with the parentheses that the fix puts around it.
    fn operand(
        &self,
        code: &Code<'_>,
        child: ExprId,
        span: TextRange,
        bounds: Bounds,
    ) -> Option<Operand> {
        let (range, wrappers) = scan::parenthesized(self.source, span, bounds.start, bounds.end)?;
        let content = &code.body.expressions[child].content;
        let wrap = if wrappers > 0 || is_atomic(content) {
            Wrap::AsIs
        } else {
            Wrap::Parentheses
        };
        Some(Operand { range, wrap })
    }

    /// Checks an index, unless both the array and the position are written in the code and fit.
    fn index(&mut self, code: &Code<'_>, id: ExprId, value: ExprId, position: ExprId) {
        let array = &code.body.expressions[value].content;
        let position_expression = &code.body.expressions[position].content;
        if is_index_in_array(array, position_expression) {
            return;
        }
        let Some(range) = self.span(code, id) else {
            return;
        };
        let fix = if self.assigned.contains(&id) {
            None
        } else {
            self.index_fix(code, id, value, position)
        };
        let message = "stops the program when the position is not in the array; `get` gives `None`";
        self.found.push(Hint {
            range,
            message,
            fix,
        });
    }

    /// The fix that reads an element with `get` instead of indexing.
    fn index_fix(
        &self,
        code: &Code<'_>,
        id: ExprId,
        value: ExprId,
        position: ExprId,
    ) -> Option<Fix> {
        let parent = self.span(code, id)?;
        let array_span = self.span(code, value)?;
        let position_span = self.span(code, position)?;
        let parent_end = usize::from(parent.end());
        let position_start = usize::from(position_span.start());
        let (array_range, _) = scan::parenthesized(
            self.source,
            array_span,
            usize::from(parent.start()),
            position_start,
        )?;
        let bracket =
            scan::skip_trivia(self.source, usize::from(array_range.end()), position_start)?;
        if !self.source.get(bracket..position_start)?.starts_with('[') {
            return None;
        }
        let after_bracket = bracket.checked_add(1)?;
        let (position_range, _) =
            scan::parenthesized(self.source, position_span, after_bracket, parent_end)?;
        let closing =
            scan::skip_trivia(self.source, usize::from(position_range.end()), parent_end)?;
        if !self.source.get(closing..parent_end)?.starts_with(']') {
            return None;
        }
        let array = Operand {
            range: array_range,
            wrap: Wrap::AsIs,
        };
        Some(Fix::Index {
            range: parent,
            array,
            position: position_range,
        })
    }

    /// Checks a call by its name, as in `split(text, separator)`.
    fn call(&mut self, code: &Code<'_>, id: ExprId, function: ExprId) {
        let Some(item) = code.checked.functions.get(&function).map(|used| used.item) else {
            return;
        };
        let Some(found) = self.library_function(item) else {
            return;
        };
        let Some(expression) = self.span(code, function) else {
            return;
        };
        let Some(range) = scan::last_identifier(self.source, expression, found.called()) else {
            return;
        };
        self.library_call(code, id, found, range);
    }

    /// Checks a call after a dot, as in `items.slice(0, 2)`.
    fn method(&mut self, code: &Code<'_>, id: ExprId, receiver: ExprId) {
        let Some(item) = code.checked.functions.get(&id).map(|used| used.item) else {
            return;
        };
        let Some(found) = self.library_function(item) else {
            return;
        };
        let Some(receiver) = self.span(code, receiver) else {
            return;
        };
        let Some(call) = self.span(code, id) else {
            return;
        };
        let end = usize::from(call.end());
        let start = usize::from(receiver.end());
        let Some(range) = scan::after_dot(self.source, start, end, found.called()) else {
            return;
        };
        self.library_call(code, id, found, range);
    }

    /// The standard library function called `item`, if it can stop the program.
    fn library_function(&self, item: ItemId) -> Option<&'static table::Function> {
        let name = self.compilation.name(item.name)?;
        table::find(self.library, item, &name)
    }

    /// Notes a call of a standard library function that can stop the program.
    fn library_call(
        &mut self,
        code: &Code<'_>,
        id: ExprId,
        function: &'static table::Function,
        range: TextRange,
    ) {
        if let Some(position) = function.text
            && is_non_empty_text(self.compilation, code, id, position)
        {
            return;
        }
        let fix = function.partner.map(|name| Fix::Rename { range, name });
        self.found.push(Hint {
            range,
            message: function.message,
            fix,
        });
    }

    /// The place of an expression.
    fn span(&self, code: &Code<'_>, id: ExprId) -> Option<TextRange> {
        let node = code.body.expressions[id].node;
        let anchor = Anchor {
            item: code.item,
            node,
        };
        self.compilation.find(anchor).map(|span| span.range)
    }

    /// The place of a division or remainder operator between its sides.
    fn operator_range(
        &self,
        code: &Code<'_>,
        left: ExprId,
        right: ExprId,
        operator: BinaryOperator,
    ) -> Option<TextRange> {
        let left = self.span(code, left)?;
        let right = self.span(code, right)?;
        let end = usize::from(right.start());
        let mut at = usize::from(left.end());
        let expected = if operator == BinaryOperator::Divide {
            '/'
        } else {
            '%'
        };
        while at < end {
            at = scan::skip_trivia(self.source, at, end)?;
            let rest = self.source.get(at..end)?;
            if rest.starts_with(')') {
                at = at.checked_add(1)?;
            } else if rest.starts_with(expected) {
                return scan::byte_range(at, at.checked_add(1)?);
            } else {
                return None;
            }
        }
        None
    }
}

/// The indexes that are the place of an assignment, and their bases.
fn assigned_places(code: &Code<'_>) -> UnorderedSet<ExprId> {
    let mut assigned = UnorderedSet::default();
    for (_, located) in code.body.expressions.iter() {
        if let Expr::Assign { place, .. } = &located.content {
            mark_place(code, *place, &mut assigned);
        }
    }
    assigned
}

/// Marks the indexes in a place that an assignment changes.
fn mark_place(code: &Code<'_>, id: ExprId, assigned: &mut UnorderedSet<ExprId>) {
    let content = &code.body.expressions[id].content;
    if matches!(content, Expr::Index { .. }) {
        assigned.insert(id);
    }
    if let Expr::Index { value, .. } | Expr::Field { value, .. } | Expr::Element { value, .. } =
        content
    {
        mark_place(code, *value, assigned);
    }
}

/// The name of the safe function for a division or remainder.
fn safe_name(operator: BinaryOperator) -> &'static str {
    if operator == BinaryOperator::Divide {
        "checked_div"
    } else {
        "checked_rem"
    }
}

/// Whether an operand can stand before a dot or in a call without parentheses.
fn is_atomic(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Local(_)
            | Expr::Function(_)
            | Expr::Const(_)
            | Expr::Constructor(_)
            | Expr::Operation { .. }
            | Expr::FunctionOf { .. }
            | Expr::Resume
            | Expr::Literal(_)
            | Expr::Call { .. }
            | Expr::MethodCall { .. }
    )
}

/// Makes a protocol diagnostic for a hint.
fn diagnostic(source: &str, hint: &Hint, encoding: Encoding) -> Value {
    let range = text::range(source, hint.range, encoding);
    json!({
        "range": reply::range(range),
        "severity": 4,
        "source": "asterion",
        "code": "can-panic",
        "message": hint.message,
    })
}

/// Whether an expression has a type for whole numbers.
fn is_whole_number(checked: &Checked, id: ExprId) -> bool {
    let Some(ty) = checked.expressions.get(&id) else {
        return false;
    };
    matches!(
        checked.types.get(*ty),
        Ty::Primitive(primitive) if primitive.integer_range().is_some()
    )
}

/// Whether an index is written in the code, in the length of an array written in the code.
fn is_index_in_array(array: &Expr, position: &Expr) -> bool {
    let Expr::List {
        elements,
        rest: None,
    } = array
    else {
        return false;
    };
    let Expr::Literal(Literal::Integer { value, .. }) = position else {
        return false;
    };
    usize::try_from(*value).is_ok_and(|position| position < elements.len())
}

/// Whether an argument is a non-empty text without interpolation, written in the code.
fn is_non_empty_text(
    compilation: &Compilation,
    code: &Code<'_>,
    id: ExprId,
    position: usize,
) -> bool {
    let Some(argument) = argument(code, id, position) else {
        return false;
    };
    let Expr::Literal(Literal::String(text)) = &code.body.expressions[argument].content else {
        return false;
    };
    compilation.name(*text).is_some_and(|text| !text.is_empty())
}

/// The expression passed for the parameter `position` of the call `id`.
fn argument(code: &Code<'_>, id: ExprId, position: usize) -> Option<ExprId> {
    let positions = code.checked.arguments.get(&id)?;
    let index = positions.iter().position(|found| *found == position)?;
    let arguments = call_arguments(code, id)?;
    arguments.get(index).map(|argument| argument.value)
}

/// The arguments of a call or of a call after a dot.
fn call_arguments<'code>(code: &'code Code<'_>, id: ExprId) -> Option<&'code [Argument]> {
    let content = &code.body.expressions[id].content;
    if let Expr::Call { arguments, .. } = content {
        return Some(arguments);
    }
    if let Expr::MethodCall { arguments, .. } = content {
        return Some(arguments);
    }
    None
}
