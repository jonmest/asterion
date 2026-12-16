//! The code of functions and tests.
//!
//! Code is written as statements where JavaScript allows them, and otherwise as an expression.

use asterion_core::{Arithmetic, Body, Comparison, Expr, ExprId, Field, Literal, VariableId};
use asterion_span::{ItemId, UnorderedMap};

use crate::matches;
use crate::names::Names;
use crate::values;

/// What happens to the value of a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// It is the result of the function.
    Result,
    /// It is the value of a block in the middle of an expression.
    Block,
    /// Nothing.
    Ignored,
}

/// The code of one function or test.
pub(crate) struct Code<'program> {
    pub(crate) body: &'program Body,
    /// The function, unless it is a test.
    own: Option<ItemId>,
    functions: &'program UnorderedMap<ItemId, String>,
    variables: UnorderedMap<VariableId, String>,
    /// The names of values that patterns look at more than once.
    pub(crate) named_values: UnorderedMap<ExprId, String>,
    /// If a loop repeats the function, and closures can keep its parameters: the names of the
    /// variables that change. Each round copies them, because a closure keeps its own round.
    changing: Option<Vec<String>>,
}

impl<'program> Code<'program> {
    pub(crate) fn new(
        body: &'program Body,
        own: Option<ItemId>,
        functions: &'program UnorderedMap<ItemId, String>,
    ) -> Self {
        let mut names = Names::default();
        let mut variables = UnorderedMap::default();
        for (id, variable) in body.variables.iter() {
            variables.insert(id, names.unique(&variable.name));
        }
        let named_values = matches::name_values(body, &mut names);
        let mut code = Self {
            body,
            own,
            functions,
            variables,
            named_values,
            changing: None,
        };
        let is_closure = |expr: &Expr| matches!(expr, Expr::Closure { .. });
        if code.ends_with_itself(body.value)
            && body.expressions.iter().any(|(_, expr)| is_closure(expr))
        {
            let parameters = body.parameters.iter();
            let names = parameters.map(|id| names.unique(&body.variables[*id].name));
            code.changing = Some(names.collect());
        }
        code
    }

    pub(crate) fn parameters(&self) -> Vec<&str> {
        match &self.changing {
            Some(names) => names.iter().map(String::as_str).collect(),
            None => self.variables(&self.body.parameters),
        }
    }

    fn variables(&self, ids: &[VariableId]) -> Vec<&str> {
        ids.iter().map(|id| self.variable(*id)).collect()
    }

    pub(crate) fn function(&self, id: ItemId) -> &str {
        self.functions.get(&id).map_or("undefined", String::as_str)
    }

    /// All statements. A function that ends by calling itself becomes a loop, so that it needs no
    /// stack (EXP-30).
    pub(crate) fn body(&self, depth: usize) -> String {
        let value = self.body.value;
        if !self.ends_with_itself(value) {
            return self.statements(value, Target::Result, depth);
        }
        let space = indent(depth);
        let code = self.statements(value, Target::Result, depth + 1);
        let mut copies = String::new();
        if let Some(changing) = &self.changing {
            for (name, value) in self.variables(&self.body.parameters).iter().zip(changing) {
                let copy = format!("{}const {name} = {value};\n", indent(depth + 1));
                copies.push_str(&copy);
            }
        }
        format!("{space}while (true) {{\n{copies}{code}{space}}}\n")
    }

    /// Whether calling the same function again is the last thing that can happen.
    fn ends_with_itself(&self, id: ExprId) -> bool {
        match &self.body.expressions[id] {
            Expr::Block { value, .. } => self.ends_with_itself(*value),
            Expr::Match { arms, .. } => arms.iter().any(|arm| self.ends_with_itself(arm.value)),
            Expr::Call { function, .. } => Some(*function) == self.own,
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Apply { .. }
            | Expr::Function { .. }
            | Expr::Closure { .. }
            | Expr::Tuple(_)
            | Expr::Create { .. }
            | Expr::List { .. }
            | Expr::Wrap { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Compare { .. }
            | Expr::Not(_)
            | Expr::Panic(_) => false,
        }
    }

    pub(crate) fn statements(&self, id: ExprId, target: Target, depth: usize) -> String {
        let space = indent(depth);
        match &self.body.expressions[id] {
            Expr::Block { steps, value } => {
                let mut text = String::new();
                for step in steps {
                    text.push_str(&self.step(*step, depth));
                }
                text.push_str(&self.statements(*value, target, depth));
                text
            }
            Expr::Match { value, arms }
                if target != Target::Ignored || arms.iter().all(|arm| arm.condition.is_none()) =>
            {
                self.branches(*value, arms, target, depth)
            }
            Expr::Call {
                function,
                arguments,
                ..
            } if target == Target::Result && Some(*function) == self.own => {
                self.repeat(arguments, depth)
            }
            Expr::Literal(Literal::Unit) if target != Target::Ignored => {
                format!("{space}return;\n")
            }
            Expr::Literal(_) | Expr::Variable(_) if target == Target::Ignored => String::new(),
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Match { .. }
            | Expr::Call { .. }
            | Expr::Apply { .. }
            | Expr::Function { .. }
            | Expr::Closure { .. }
            | Expr::Tuple(_)
            | Expr::Create { .. }
            | Expr::List { .. }
            | Expr::Wrap { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Compare { .. }
            | Expr::Not(_)
            | Expr::Panic(_) => {
                // In parentheses, the braces of a record are not a block.
                if target == Target::Ignored {
                    format!("{space}{};\n", self.operand(id, depth))
                } else {
                    format!("{space}return {};\n", self.expr(id, depth))
                }
            }
        }
    }

    /// Starts the function again with other arguments.
    fn repeat(&self, arguments: &[ExprId], depth: usize) -> String {
        let space = indent(depth);
        let names = self.parameters().join(", ");
        let values = self.list(arguments, depth);
        match arguments {
            [] => format!("{space}continue;\n"),
            [_] => format!("{space}{names} = {values};\n{space}continue;\n"),
            _ => format!("{space}[{names}] = [{values}];\n{space}continue;\n"),
        }
    }

    pub(crate) fn expr(&self, id: ExprId, depth: usize) -> String {
        match &self.body.expressions[id] {
            Expr::Literal(value) => values::literal(value),
            Expr::Variable(id) => self.variable(*id).to_owned(),
            Expr::Block { .. } => self.block(id, depth),
            Expr::Match { value, arms } => {
                let choice = self.choice(*value, arms, depth);
                choice.unwrap_or_else(|| self.block(id, depth))
            }
            Expr::Call {
                function,
                arguments,
                ..
            } => {
                let arguments = self.list(arguments, depth);
                format!("{}({arguments})", self.function(*function))
            }
            Expr::Apply {
                function,
                arguments,
            } => {
                let function = self.operand(*function, depth);
                format!("{function}({})", self.list(arguments, depth))
            }
            Expr::Function { function, .. } => self.function(*function).to_owned(),
            Expr::Closure { parameters, value } => self.closure(parameters, *value, depth),
            Expr::Tuple(parts) => format!("[{}]", self.list(parts, depth)),
            Expr::Create {
                variant, fields, ..
            } => self.create(variant.as_deref(), fields, depth),
            Expr::List { elements, rest, .. } => self.linked_list(elements, *rest, depth),
            Expr::Wrap { value, .. } => self.expr(*value, depth),
            Expr::Element { value, position } => {
                format!("{}[{position}]", self.operand(*value, depth))
            }
            Expr::Field { value, name } => format!("{}.{name}", self.operand(*value, depth)),
            Expr::Arithmetic {
                operator,
                ty,
                left,
                right,
            } => {
                let (left, right) = (self.operand(*left, depth), self.operand(*right, depth));
                format!("$.{}({})", ty.name(), calculation(*operator, &left, &right))
            }
            Expr::Negate { ty, operand } => {
                format!("$.{}(-{})", ty.name(), self.operand(*operand, depth))
            }
            Expr::Compare {
                operator,
                left,
                right,
            } => {
                let (left, right) = (self.operand(*left, depth), self.operand(*right, depth));
                format!("{left} {} {right}", symbol(*operator))
            }
            Expr::Not(operand) => format!("!{}", self.operand(*operand, depth)),
            Expr::Panic(message) => format!("$.panic({})", self.expr(*message, depth)),
        }
    }

    /// Statements in the middle of an expression.
    fn block(&self, id: ExprId, depth: usize) -> String {
        let code = self.statements(id, Target::Block, depth + 1);
        format!("(() => {{\n{code}{}}})()", indent(depth))
    }

    fn closure(&self, parameters: &[VariableId], value: ExprId, depth: usize) -> String {
        let parameters = self.variables(parameters).join(", ");
        let needs_statements = matches!(
            self.body.expressions[value],
            Expr::Block { .. } | Expr::Match { .. }
        );
        if !needs_statements {
            return format!("({parameters}) => {}", self.operand(value, depth));
        }
        // Its result is not the result of the function around it.
        let code = self.statements(value, Target::Block, depth + 1);
        format!("({parameters}) => {{\n{code}{}}}", indent(depth))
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

    /// An expression next to an operator.
    pub(crate) fn operand(&self, id: ExprId, depth: usize) -> String {
        let text = self.expr(id, depth);
        self.in_parentheses(id, &text)
    }

    /// Puts parentheses around the text of an expression, if an operator next to it needs them.
    pub(crate) fn in_parentheses(&self, id: ExprId, text: &str) -> String {
        let needs_parentheses = match &self.body.expressions[id] {
            Expr::Match { .. }
            | Expr::Compare { .. }
            | Expr::Closure { .. }
            | Expr::Create { .. } => true,
            Expr::Literal(Literal::Integer(value, _)) => *value < 0,
            Expr::Wrap { value, .. } => return self.in_parentheses(*value, text),
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Block { .. }
            | Expr::Call { .. }
            | Expr::Apply { .. }
            | Expr::Function { .. }
            | Expr::Tuple(_)
            | Expr::List { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Not(_)
            | Expr::Panic(_) => false,
        };
        if needs_parentheses {
            format!("({text})")
        } else {
            text.to_owned()
        }
    }

    fn list(&self, ids: &[ExprId], depth: usize) -> String {
        let values: Vec<_> = ids.iter().map(|id| self.expr(*id, depth)).collect();
        values.join(", ")
    }

    pub(crate) fn variable(&self, id: VariableId) -> &str {
        self.variables.get(&id).map_or("undefined", String::as_str)
    }
}

pub(crate) fn indent(depth: usize) -> String {
    "  ".repeat(depth)
}

fn calculation(operator: Arithmetic, left: &str, right: &str) -> String {
    match operator {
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
