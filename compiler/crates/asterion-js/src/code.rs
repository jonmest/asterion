//! The code of functions and tests.
//!
//! Code is written as statements where JavaScript allows them, and otherwise as an expression.

use asterion_core::{
    Arithmetic, Body, Comparison, Effects, Expr, ExprId, Field, Function, Literal, Ty, VariableId,
};
use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::effects::HANDLERS;
use crate::handlers;
use crate::handlers::STOP;
use crate::hidden::HiddenParameters;
use crate::keys::Keys;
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
    /// It is the value of a clause, which says how the code goes on.
    Clause,
    /// Nothing.
    Ignored,
}

/// What the code of every function needs to know about the others.
pub(crate) struct Shared {
    /// The names of all functions.
    pub(crate) functions: UnorderedMap<ItemId, String>,
    pub(crate) keys: Keys,
    pub(crate) hidden: HiddenParameters,
}

/// The code of one function or test.
pub(crate) struct Code<'program> {
    pub(crate) body: &'program Body,
    /// The function, unless it is a test.
    own: Option<ItemId>,
    pub(crate) shared: &'program Shared,
    pub(crate) hidden_parameters: Vec<String>,
    variables: UnorderedMap<VariableId, String>,
    /// The names of values that patterns look at more than once.
    pub(crate) named_values: UnorderedMap<ExprId, String>,
    /// The expressions that contain a `resume` for the clause around them.
    pub(crate) resuming: UnorderedSet<ExprId>,
    /// If a loop repeats the function, and closures can keep its parameters: the names of the
    /// variables that change, first those for `hidden_parameters`. Each round copies them, because a
    /// closure keeps its own round.
    changing: Option<Vec<String>>,
}

impl<'program> Code<'program> {
    pub(crate) fn new(
        body: &'program Body,
        own: Option<&'program Function>,
        shared: &'program Shared,
    ) -> Self {
        let mut names = Names::default();
        let mut variables = UnorderedMap::default();
        for (id, variable) in body.variables.iter() {
            variables.insert(id, names.unique(&variable.name));
        }
        let named_values = matches::name_values(body, &mut names);
        let hidden_parameters = own.map_or_else(Vec::new, |own| shared.hidden_parameters(own));
        let mut code = Self {
            body,
            own: own.map(|own| own.id),
            shared,
            hidden_parameters,
            variables,
            named_values,
            resuming: handlers::resuming(body),
            changing: None,
        };
        let is_closure = |expr: &Expr| matches!(expr, Expr::Closure { .. });
        if code.ends_with_itself(body.value)
            && body.expressions.iter().any(|(_, expr)| is_closure(expr))
        {
            let keys = code
                .hidden_parameters
                .iter()
                .map(|name| format!("{name}$2"));
            let parameters = body.parameters.iter();
            let parameters = parameters.map(|id| names.unique(&body.variables[*id].name));
            code.changing = Some(keys.chain(parameters).collect());
        }
        code
    }

    /// The parameters of the function.
    pub(crate) fn parameters(&self) -> String {
        let mut parameters = self.inputs();
        if !self.body.effects.is_pure() {
            parameters.push(HANDLERS);
        }
        parameters.join(", ")
    }

    /// The parameters that another round of the loop changes.
    fn inputs(&self) -> Vec<&str> {
        match &self.changing {
            Some(names) => names.iter().map(String::as_str).collect(),
            None => self.kept_inputs(),
        }
    }

    /// The names of the parameters inside of the loop.
    fn kept_inputs(&self) -> Vec<&str> {
        let keys = self.hidden_parameters.iter().map(String::as_str);
        keys.chain(self.variables(&self.body.parameters)).collect()
    }

    pub(crate) fn variables(&self, ids: &[VariableId]) -> Vec<&str> {
        ids.iter().map(|id| self.variable(*id)).collect()
    }

    pub(crate) fn function(&self, id: ItemId) -> &str {
        let name = self.shared.functions.get(&id);
        name.map_or("undefined", String::as_str)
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
            for (name, value) in self.kept_inputs().iter().zip(changing) {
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
            | Expr::Perform { .. }
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Try { .. }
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
                types,
                arguments,
                effects,
            } if target == Target::Result && Some(*function) == self.own => {
                let hidden = self.shared.hidden_arguments(*function, types);
                self.repeat(hidden, arguments, effects, depth)
            }
            Expr::Resume(value) if target == Target::Clause => {
                self.statements(*value, Target::Block, depth)
            }
            Expr::Literal(Literal::Unit) if matches!(target, Target::Result | Target::Block) => {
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
            | Expr::Perform { .. }
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Try { .. }
            | Expr::Panic(_) => self.last(id, target, depth),
        }
    }

    /// A value that becomes one statement.
    fn last(&self, id: ExprId, target: Target, depth: usize) -> String {
        let space = indent(depth);
        match target {
            // In parentheses, the braces of a record are not a block.
            Target::Ignored => format!("{space}{};\n", self.operand(id, depth)),
            Target::Clause => format!("{space}return {STOP}({});\n", self.expr(id, depth)),
            Target::Result | Target::Block => format!("{space}return {};\n", self.expr(id, depth)),
        }
    }

    /// Starts the function again with other arguments.
    fn repeat(
        &self,
        hidden: Vec<String>,
        arguments: &[ExprId],
        effects: &Effects,
        depth: usize,
    ) -> String {
        let space = indent(depth);
        let mut names = self.inputs();
        let is_same = hidden == self.hidden_parameters;
        let mut values = hidden;
        if is_same {
            names.drain(..values.len());
            values.clear();
        }
        values.extend(arguments.iter().map(|id| self.expr(*id, depth)));
        // With the same types, the next round also has the same handlers.
        if !is_same && !effects.row.is_pure() {
            names.push(HANDLERS);
            values.push(self.handlers(effects));
        }
        let (names, count, values) = (names.join(", "), values.len(), values.join(", "));
        match count {
            0 => format!("{space}continue;\n"),
            1 => format!("{space}{names} = {values};\n{space}continue;\n"),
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
                types,
                arguments,
                effects,
            } => {
                let hidden = self.shared.hidden_arguments(*function, types);
                let arguments = self.arguments(hidden, arguments, effects, depth);
                format!("{}({arguments})", self.function(*function))
            }
            Expr::Apply {
                function,
                arguments,
                effects,
            } => {
                let function = self.operand(*function, depth);
                let arguments = self.arguments(Vec::new(), arguments, effects, depth);
                format!("{function}({arguments})")
            }
            Expr::Function { function, types } => self.function_value(*function, types),
            Expr::Closure {
                parameters,
                effects,
                value,
            } => self.closure(parameters, effects, *value, depth),
            Expr::Perform { .. } | Expr::Handle { .. } | Expr::Resume(_) | Expr::Try { .. } => {
                self.effect(id, depth)
            }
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
            Expr::Arithmetic { .. } | Expr::Negate { .. } | Expr::Compare { .. } => {
                self.calculation(id, depth)
            }
            Expr::Not(operand) => format!("!{}", self.operand(*operand, depth)),
            Expr::Panic(message) => format!("$.panic({})", self.expr(*message, depth)),
        }
    }

    fn calculation(&self, id: ExprId, depth: usize) -> String {
        let expr = &self.body.expressions[id];
        if let Expr::Arithmetic {
            operator,
            ty,
            left,
            right,
        } = expr
        {
            let (left, right) = (self.operand(*left, depth), self.operand(*right, depth));
            return format!("$.{}({})", ty.name(), calculation(*operator, &left, &right));
        }
        if let Expr::Compare {
            operator,
            left,
            right,
        } = expr
        {
            let (left, right) = (self.operand(*left, depth), self.operand(*right, depth));
            return format!("{left} {} {right}", symbol(*operator));
        }
        if let Expr::Negate { ty, operand } = expr {
            return format!("$.{}(-{})", ty.name(), self.operand(*operand, depth));
        }
        String::new()
    }

    /// Statements in the middle of an expression.
    fn block(&self, id: ExprId, depth: usize) -> String {
        let code = self.statements(id, Target::Block, depth + 1);
        let space = indent(depth);
        if self.resuming.contains(&id) {
            return format!("(yield* (function* () {{\n{code}{space}}})())");
        }
        format!("(() => {{\n{code}{space}}})()")
    }

    fn closure(
        &self,
        parameters: &[VariableId],
        effects: &Ty,
        value: ExprId,
        depth: usize,
    ) -> String {
        let mut parameters = self.variables(parameters);
        if !effects.is_pure() {
            parameters.push(HANDLERS);
        }
        self.arrow(&parameters.join(", "), value, depth)
    }

    pub(crate) fn arrow(&self, parameters: &str, value: ExprId, depth: usize) -> String {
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
            | Expr::Perform { .. }
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Try { .. }
            | Expr::Panic(_) => false,
        };
        if needs_parentheses {
            format!("({text})")
        } else {
            text.to_owned()
        }
    }

    pub(crate) fn list(&self, ids: &[ExprId], depth: usize) -> String {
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
