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
        if let Expr::Tuple(elements) = expr {
            return format!("[{}]", self.list(elements, depth));
        }
        if let Expr::Array { elements, .. } = expr {
            let code = format!("[{}]", self.list(elements, depth));
            let is_constant = elements
                .iter()
                .all(|element| matches!(self.body.expressions[*element], Expr::Literal(_)));
            if is_constant {
                return self.shared.constants.borrow_mut().array(code);
            }
            return code;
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
            place,
        } = expr
        {
            let (left, right) = (self.operand(*left, depth), self.operand(*right, depth));
            let place = place.as_deref();
            let mark = self.mark(id);
            let site = Site { mark: &mark, place };
            let value = calculation(*operator, *ty, [&left, &right], site);
            return checked(*ty, &value, site);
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
        if let Expr::Negate { ty, operand, place } = expr {
            let place = place.as_deref();
            let value = format!("-{}", self.operand(*operand, depth));
            let mark = self.mark(id);
            return checked(*ty, &value, Site { mark: &mark, place });
        }
        String::new()
    }

    /// The runtime puts the elements together, because a long list would be deeply nested here.
    fn linked_list(&self, elements: &[ExprId], rest: Option<ExprId>, depth: usize) -> String {
        if elements.is_empty() {
            return match rest {
                Some(rest) => self.operand(rest, depth),
                None => self
                    .shared
                    .constants
                    .borrow_mut()
                    .value("{ tag: \"Empty\" }".to_owned()),
            };
        }
        let elements = self.list(elements, depth);
        match rest {
            Some(rest) => format!("$.list([{elements}], {})", self.expr(rest, depth)),
            None => format!("$.list([{elements}])"),
        }
    }

    /// An object. What kind of variant it is stands in `tag`.
    fn create(&self, variant: Option<&str>, fields: &[Field], depth: usize) -> String {
        let tag = variant.map(|variant| format!("tag: {}", values::string(variant)));
        let fields_empty = fields.is_empty();
        let fields = fields.iter().map(|Field { name, value }| {
            let value = self.expr(*value, depth);
            // Without brackets, this name would set something else.
            if name == "__proto__" {
                return format!("[\"{name}\"]: {value}");
            }
            format!("{}: {value}", values::field(variant, name))
        });
        let parts: Vec<_> = tag.into_iter().chain(fields).collect();
        let code = if parts.is_empty() {
            "{}".to_owned()
        } else {
            format!("{{ {} }}", parts.join(", "))
        };
        if fields_empty {
            return self.shared.constants.borrow_mut().value(code);
        }
        code
    }

    /// Text with values in it. JavaScript writes whole numbers, `Char`, and `Bool` as Asterion does.
    /// If the text gets too long, JavaScript says that it happened at the value that was too much,
    /// so each one after the first part has the mark of the text (`id`).
    pub(crate) fn template(&self, id: ExprId, parts: &[ExprId], depth: usize) -> String {
        let parts = parts.iter().enumerate().map(|(position, part)| {
            let expr = &self.body.expressions[*part];
            if let Expr::Literal(Literal::String(text)) = expr {
                return values::in_template(text);
            }
            let mark = if position > 0 {
                self.mark(id)
            } else {
                String::new()
            };
            let Expr::Text { value, ty } = expr else {
                return format!("${{{mark}{}}}", self.expr(*part, depth));
            };
            if let Ty::Float(ty) = ty {
                return format!(
                    "${{{mark}$.{}_text({})}}",
                    ty.name(),
                    self.expr(*value, depth)
                );
            }
            format!("${{{mark}{}}}", self.expr(*value, depth))
        });
        format!("`{}`", parts.collect::<String>())
    }
}

/// Where a calculation is that can panic.
#[derive(Clone, Copy)]
struct Site<'code> {
    /// The mark of its calls (MODE-42).
    mark: &'code str,
    /// Its place, if that is known (MODE-26).
    place: Option<&'code str>,
}

/// The result of a calculation, as a value of its type. If it does not fit, the panic says where
/// the calculation is (MODE-26), with its place as the last argument.
fn checked(ty: Number, value: &str, site: Site<'_>) -> String {
    let Site { mark, place } = site;
    match ty {
        Number::Float(Float::F64) => value.to_owned(),
        Number::Float(Float::F32) => format!("Math.fround({value})"),
        Number::Integer(ty) => format!("$.{}{mark}({value}{})", ty.name(), with_place(place)),
    }
}

/// The last argument of a check that says where a panic happened, if that is known.
fn with_place(place: Option<&str>) -> String {
    place.map_or_else(String::new, |place| format!(", {}", values::string(place)))
}

fn calculation(
    operator: Arithmetic,
    ty: Number,
    [left, right]: [&str; 2],
    site: Site<'_>,
) -> String {
    let Site { mark, place } = site;
    let is_float = matches!(ty, Number::Float(_));
    match operator {
        Arithmetic::Divide if is_float => format!("{left} / {right}"),
        Arithmetic::Remainder if is_float => format!("{left} % {right}"),
        Arithmetic::Add => format!("{left} + {right}"),
        Arithmetic::Subtract => format!("{left} - {right}"),
        Arithmetic::Multiply => format!("{left} * {right}"),
        Arithmetic::Divide => format!("$.divide{mark}({left}, {right}{})", with_place(place)),
        Arithmetic::Remainder => format!("$.remainder{mark}({left}, {right}{})", with_place(place)),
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
