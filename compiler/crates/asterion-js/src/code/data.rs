//! Records, lists, arrays, text, and calculations.

use asterion_core::{Arithmetic, Comparison, Expr, ExprId, Field, Float, Literal, Number, Ty};

use crate::code::statements::Code;
use crate::values;

impl Code<'_> {
    pub(crate) fn part(&self, id: ExprId, depth: usize) -> String {
        let expr = &self.body.expressions[id];
        if let Expr::Element { value, position } = expr {
            return format!("{}[{position}]", self.operand(*value, depth));
        }
        if let Expr::Field { value, name } = expr {
            return format!("{}.{name}", self.operand(*value, depth));
        }
        String::new()
    }

    /// A tuple, array, record, variant, or list.
    pub(crate) fn created(&self, id: ExprId, depth: usize) -> String {
        let expr = &self.body.expressions[id];
        if let Expr::Tuple(elements) | Expr::Array { elements, .. } = expr {
            return format!("[{}]", self.list(elements, depth));
        }
        if let Expr::Create {
            variant, fields, ..
        } = expr
        {
            return self.create(variant.as_deref(), fields, depth);
        }
        if let Expr::List { elements, rest, .. } = expr {
            return self.linked_list(elements, *rest, depth);
        }
        String::new()
    }

    pub(crate) fn calculation(&self, id: ExprId, depth: usize) -> String {
        let expr = &self.body.expressions[id];
        if let Expr::Arithmetic {
            operator,
            ty,
            left,
            right,
        } = expr
        {
            let (left, right) = (self.operand(*left, depth), self.operand(*right, depth));
            return checked(*ty, &calculation(*operator, *ty, &left, &right));
        }
        if let Expr::Compare {
            operator,
            left,
            right,
            ty,
        } = expr
        {
            let is_order = !matches!(operator, Comparison::Equal | Comparison::NotEqual);
            let function = if let Ty::Float(_) = ty {
                // `NaN` is not equal to itself in JavaScript.
                Some("compareFloats")
            } else if is_order && matches!(ty, Ty::Char | Ty::String) {
                // JavaScript compares the halves of characters such as emoji.
                Some("compareText")
            } else {
                None
            };
            if let Some(function) = function {
                let (left, right) = (self.expr(*left, depth), self.expr(*right, depth));
                return format!("$.{function}({left}, {right}) {} 0", symbol(*operator));
            }
            let (left, right) = (self.operand(*left, depth), self.operand(*right, depth));
            return format!("{left} {} {right}", symbol(*operator));
        }
        if let Expr::Negate { ty, operand } = expr {
            return checked(*ty, &format!("-{}", self.operand(*operand, depth)));
        }
        String::new()
    }

    /// The runtime puts the elements together, because a long list would be deeply nested here.
    fn linked_list(&self, elements: &[ExprId], rest: Option<ExprId>, depth: usize) -> String {
        let elements = self.list(elements, depth);
        match rest {
            Some(rest) => format!("$.list([{elements}], {})", self.expr(rest, depth)),
            None => format!("$.list([{elements}])"),
        }
    }

    /// An object. What kind of variant it is stands in `tag`.
    fn create(&self, variant: Option<&str>, fields: &[Field], depth: usize) -> String {
        let tag = variant.map(|variant| format!("tag: {}", values::string(variant)));
        let fields = fields.iter().map(|Field { name, value }| {
            let value = self.expr(*value, depth);
            // Without brackets, this name would set something else.
            if name == "__proto__" {
                return format!("[\"{name}\"]: {value}");
            }
            format!("{}: {value}", values::field(variant, name))
        });
        let parts: Vec<_> = tag.into_iter().chain(fields).collect();
        if parts.is_empty() {
            return "{}".to_owned();
        }
        format!("{{ {} }}", parts.join(", "))
    }

    /// Text with values in it. JavaScript writes whole numbers, `Char`, and `Bool` as Asterion does.
    pub(crate) fn template(&self, parts: &[ExprId], depth: usize) -> String {
        let parts = parts.iter().map(|part| {
            let expr = &self.body.expressions[*part];
            if let Expr::Literal(Literal::String(text)) = expr {
                return values::in_template(text);
            }
            let Expr::Text { value, ty } = expr else {
                return format!("${{{}}}", self.expr(*part, depth));
            };
            if let Ty::Float(ty) = ty {
                return format!("${{$.{}_text({})}}", ty.name(), self.expr(*value, depth));
            }
            format!("${{{}}}", self.expr(*value, depth))
        });
        format!("`{}`", parts.collect::<String>())
    }
}

/// The result of a calculation, as a value of its type.
fn checked(ty: Number, value: &str) -> String {
    match ty {
        Number::Float(Float::F64) => value.to_owned(),
        Number::Float(Float::F32) => format!("Math.fround({value})"),
        Number::Integer(ty) => format!("$.{}({value})", ty.name()),
    }
}

fn calculation(operator: Arithmetic, ty: Number, left: &str, right: &str) -> String {
    let is_float = matches!(ty, Number::Float(_));
    match operator {
        Arithmetic::Divide if is_float => format!("{left} / {right}"),
        Arithmetic::Remainder if is_float => format!("{left} % {right}"),
        Arithmetic::Add => format!("{left} + {right}"),
        Arithmetic::Subtract => format!("{left} - {right}"),
        Arithmetic::Multiply => format!("{left} * {right}"),
        Arithmetic::Divide => format!("$.divide({left}, {right})"),
        Arithmetic::Remainder => format!("$.remainder({left}, {right})"),
    }
}

fn symbol(operator: Comparison) -> &'static str {
    match operator {
        Comparison::Equal => "===",
        Comparison::NotEqual => "!==",
        Comparison::Less => "<",
        Comparison::LessOrEqual => "<=",
        Comparison::Greater => ">",
        Comparison::GreaterOrEqual => ">=",
    }
}
