//! Finds the places where a program can panic, and makes a hint for each.

use asterion_compile::{
    BinaryOperator, Checked, Code, Compilation, Expr, ExprId, Library, Literal, Ty,
};
use asterion_span::{Anchor, FileId, TextRange, TextSize};
use serde_json::{Value, json};

use crate::reply;
use crate::text::{self, Encoding};

/// What one hint says, and where it points.
struct Found {
    range: TextRange,
    message: &'static str,
}

/// The walk over one file of checked code.
struct Walk<'view> {
    compilation: &'view Compilation,
    source: &'view str,
    found: Vec<Found>,
}

/// The hints for `file`: operations that can stop the program, in the order of the code.
pub(crate) fn of(
    compilation: &Compilation,
    _library: &Library,
    file: FileId,
    encoding: Encoding,
) -> Vec<Value> {
    let source = compilation.files[file].text();
    let mut walk = Walk {
        compilation,
        source,
        found: Vec::new(),
    };
    walk.file(file);
    let mut found = walk.found;
    found.sort_by_key(|hint| (hint.range.start(), hint.range.end(), hint.message));
    let hints = found.iter().map(|hint| diagnostic(source, hint, encoding));
    hints.collect()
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
        for (id, located) in code.body.expressions.iter() {
            let content = &located.content;
            if let Expr::Binary {
                operator,
                left,
                right,
            } = content
            {
                self.binary(code, *operator, [*left, *right]);
            } else if let Expr::Index { value, position } = content {
                self.index(code, id, *value, *position);
            }
        }
    }

    /// Checks a binary operator, if it is a division or remainder of whole numbers.
    fn binary(&mut self, code: &Code<'_>, operator: BinaryOperator, [left, right]: [ExprId; 2]) {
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
        let Some(range) = self.operator_range(code, left, right, operator) else {
            return;
        };
        let message = if operator == BinaryOperator::Divide {
            "can stop the program when the divisor is 0; `checked_div` gives `None`"
        } else {
            "can stop the program when the divisor is 0; `checked_rem` gives `None`"
        };
        self.found.push(Found { range, message });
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
        let message = "stops the program when the position is not in the array; `get` gives `None`";
        self.found.push(Found { range, message });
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
            at = skip_trivia(self.source, at, end)?;
            let rest = self.source.get(at..end)?;
            if rest.starts_with(')') {
                at = at.checked_add(1)?;
            } else if rest.starts_with(expected) {
                return byte_range(at, at.checked_add(1)?);
            } else {
                return None;
            }
        }
        None
    }
}

/// Makes a protocol diagnostic for a hint.
fn diagnostic(source: &str, hint: &Found, encoding: Encoding) -> Value {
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

/// The place after whitespace and comments from `at`.
fn skip_trivia(text: &str, mut at: usize, end: usize) -> Option<usize> {
    loop {
        if at >= end {
            return Some(at);
        }
        let rest = text.get(at..end)?;
        let character = rest.chars().next()?;
        if character.is_whitespace() {
            at = at.checked_add(character.len_utf8())?;
        } else if rest.starts_with("//") {
            at = rest
                .find('\n')
                .map_or(end, |newline| at.saturating_add(newline).saturating_add(1));
        } else if rest.starts_with("/*") {
            at = skip_block_comment(text, at, end)?;
        } else {
            return Some(at);
        }
    }
}

/// The place after the block comment that starts at `at`.
fn skip_block_comment(text: &str, mut at: usize, end: usize) -> Option<usize> {
    let mut depth = 0_usize;
    while at < end {
        let rest = text.get(at..end)?;
        if rest.starts_with("/*") {
            depth = depth.checked_add(1)?;
            at = at.checked_add(2)?;
        } else if rest.starts_with("*/") {
            depth = depth.checked_sub(1)?;
            at = at.checked_add(2)?;
            if depth == 0 {
                return Some(at);
            }
        } else {
            let character = rest.chars().next()?;
            at = at.checked_add(character.len_utf8())?;
        }
    }
    Some(end)
}

fn byte_range(start: usize, end: usize) -> Option<TextRange> {
    let start = TextSize::try_from(start).ok()?;
    let end = TextSize::try_from(end).ok()?;
    Some(TextRange::new(start, end))
}
