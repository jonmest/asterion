//! The code of functions and tests.
//!
//! Code is written as statements where JavaScript allows them, and otherwise as an expression.

use asterion_core::{
    Arithmetic, Arm, Body, Comparison, Expr, ExprId, Integer, Literal, Pattern, Step, VariableId,
};
use asterion_span::{ItemId, UnorderedMap};

use crate::names::Names;

/// What happens to the value of a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// It is the result of the function.
    Result,
    /// It is the value of a block in the middle of an expression.
    Block,
    /// Nothing.
    Ignored,
}

/// The code of one function or test.
pub(crate) struct Code<'program> {
    body: &'program Body,
    /// The function, unless it is a test.
    own: Option<ItemId>,
    functions: &'program UnorderedMap<ItemId, String>,
    variables: UnorderedMap<VariableId, String>,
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
        Self {
            body,
            own,
            functions,
            variables,
        }
    }

    pub(crate) fn parameters(&self) -> Vec<&str> {
        let parameters = self.body.parameters.iter();
        parameters.map(|id| self.variable(*id)).collect()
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
        format!("{space}while (true) {{\n{code}{space}}}\n")
    }

    /// Whether calling the same function again is the last thing that can happen.
    fn ends_with_itself(&self, id: ExprId) -> bool {
        match &self.body.expressions[id] {
            Expr::Block { value, .. } => self.ends_with_itself(*value),
            Expr::Match { arms, .. } => arms.iter().any(|arm| self.ends_with_itself(arm.value)),
            Expr::Call { function, .. } => Some(*function) == self.own,
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Compare { .. }
            | Expr::Not(_)
            | Expr::Panic(_) => false,
        }
    }

    fn statements(&self, id: ExprId, target: Target, depth: usize) -> String {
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
            Expr::Match { value, arms } => self.branches(*value, arms, target, depth),
            Expr::Call {
                function,
                arguments,
            } if target == Target::Result && Some(*function) == self.own => {
                self.repeat(arguments, depth)
            }
            Expr::Literal(Literal::Unit) if target != Target::Ignored => {
                format!("{space}return;\n")
            }
            Expr::Literal(_) | Expr::Variable(_) if target == Target::Ignored => String::new(),
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Call { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Compare { .. }
            | Expr::Not(_)
            | Expr::Panic(_) => {
                let keyword = if target == Target::Ignored {
                    ""
                } else {
                    "return "
                };
                format!("{space}{keyword}{};\n", self.expr(id, depth))
            }
        }
    }

    fn step(&self, step: Step, depth: usize) -> String {
        let Some(variable) = step.variable else {
            return self.statements(step.value, Target::Ignored, depth);
        };
        let name = self.variable(variable);
        let value = self.expr(step.value, depth);
        format!("{}const {name} = {value};\n", indent(depth))
    }

    /// The arms of a `match`. A `Bool` has two, so its value is looked at only once.
    fn branches(&self, value: ExprId, arms: &[Arm], target: Target, depth: usize) -> String {
        let Some((arm, others)) = arms.split_first() else {
            return String::new();
        };
        if others.is_empty() {
            return self.statements(arm.value, target, depth);
        }
        let space = indent(depth);
        let condition = match arm.pattern {
            Pattern::Bool(true) => self.expr(value, depth),
            Pattern::Bool(false) => format!("!{}", self.operand(value, depth)),
        };
        let then = self.statements(arm.value, target, depth + 1);
        let otherwise = self.branches(value, others, target, depth + 1);
        let otherwise = if otherwise.is_empty() {
            String::new()
        } else {
            format!(" else {{\n{otherwise}{space}}}")
        };
        format!("{space}if ({condition}) {{\n{then}{space}}}{otherwise}\n")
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

    fn expr(&self, id: ExprId, depth: usize) -> String {
        match &self.body.expressions[id] {
            Expr::Literal(value) => literal(value),
            Expr::Variable(id) => self.variable(*id).to_owned(),
            Expr::Block { .. } => {
                let code = self.statements(id, Target::Block, depth + 1);
                format!("(() => {{\n{code}{}}})()", indent(depth))
            }
            Expr::Match { value, arms } => self.choice(*value, arms, depth),
            Expr::Call {
                function,
                arguments,
            } => format!(
                "{}({})",
                self.function(*function),
                self.list(arguments, depth)
            ),
            Expr::Arithmetic {
                operator,
                ty,
                left,
                right,
            } => {
                let (left, right) = (self.operand(*left, depth), self.operand(*right, depth));
                let result = match operator {
                    Arithmetic::Add => format!("{left} + {right}"),
                    Arithmetic::Subtract => format!("{left} - {right}"),
                    Arithmetic::Multiply => format!("{left} * {right}"),
                    Arithmetic::Divide => format!("$.divide({left}, {right})"),
                    Arithmetic::Remainder => format!("$.remainder({left}, {right})"),
                };
                format!("$.{}({result})", ty.name())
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

    /// An expression next to an operator.
    fn operand(&self, id: ExprId, depth: usize) -> String {
        let text = self.expr(id, depth);
        let needs_parentheses = match &self.body.expressions[id] {
            Expr::Match { .. } | Expr::Compare { .. } => true,
            Expr::Literal(Literal::Integer(value, _)) => *value < 0,
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Block { .. }
            | Expr::Call { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Not(_)
            | Expr::Panic(_) => false,
        };
        if needs_parentheses {
            format!("({text})")
        } else {
            text
        }
    }

    /// The arms of a `match` in the middle of an expression.
    fn choice(&self, value: ExprId, arms: &[Arm], depth: usize) -> String {
        let Some((arm, others)) = arms.split_first() else {
            return "undefined".to_owned();
        };
        let then = self.expr(arm.value, depth);
        if others.is_empty() {
            return then;
        }
        let value_text = self.operand(value, depth);
        let otherwise = self.choice(value, others, depth);
        match arm.pattern {
            Pattern::Bool(true) => format!("{value_text} ? {then} : {otherwise}"),
            Pattern::Bool(false) => format!("!{value_text} ? {then} : {otherwise}"),
        }
    }

    fn list(&self, ids: &[ExprId], depth: usize) -> String {
        let values: Vec<_> = ids.iter().map(|id| self.expr(*id, depth)).collect();
        values.join(", ")
    }

    fn variable(&self, id: VariableId) -> &str {
        self.variables.get(&id).map_or("undefined", String::as_str)
    }
}

fn indent(depth: usize) -> String {
    "  ".repeat(depth)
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

fn literal(literal: &Literal) -> String {
    match literal {
        // Ordinary numbers cannot hold all values of these types (TYP-05).
        Literal::Integer(value, Integer::I64 | Integer::U64) => format!("{value}n"),
        Literal::Integer(value, _) => value.to_string(),
        Literal::Bool(value) => value.to_string(),
        Literal::String(text) => string(text),
        Literal::Unit => "undefined".to_owned(),
    }
}

/// Text in quotes.
pub(crate) fn string(text: &str) -> String {
    let mut quoted = "\"".to_owned();
    for character in text.chars() {
        match character {
            '"' | '\\' => quoted.extend(['\\', character]),
            '\n' => quoted.push_str("\\n"),
            _ if character.is_control() => {
                quoted.extend(character.escape_unicode());
            }
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    #[test]
    fn text_is_quoted() {
        assert_eq!(super::string("a \"b\" \\ å"), r#""a \"b\" \\ å""#);
        assert_eq!(super::string("a\nb\0"), r#""a\nb\u{0}""#);
    }
}
